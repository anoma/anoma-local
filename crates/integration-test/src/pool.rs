//! A Nostr relay and a Blossom server in this process, for the tests and the benchmarks of the intent pools.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::IntoResponse;
use blossom_rs::{BlobServer, MemoryBackend};
use nostr_sdk::local_relay::{LocalRelay, LocalRelayBuilder, WritePolicy, WritePolicyResult};
use nostr_sdk::prelude::{Event, Kind, MachineReadablePrefix};
use tokio::net::TcpListener;

/// The largest event that the relay takes, a common limit of public relays.
pub const RELAY_EVENT_LIMIT: usize = 64 * 1024;

pub async fn relay() -> anyhow::Result<LocalRelay> {
    run(LocalRelay::builder()).await
}

/// The relay of `relay` on `port` of the loopback address.
pub async fn relay_on(port: u16) -> anyhow::Result<LocalRelay> {
    run(LocalRelay::builder()
        .addr(Ipv4Addr::LOCALHOST.into())
        .port(port))
    .await
}

/// The relay of `relay` that refuses each event of `kind` until the refusal ends.
pub async fn relay_refusing(kind: Kind) -> anyhow::Result<(LocalRelay, Refusal)> {
    let refusal = Refusal::new();
    let policy = RefuseKind {
        kind,
        refusal: refusal.clone(),
    };
    Ok((
        run(LocalRelay::builder().write_policy(policy)).await?,
        refusal,
    ))
}

/// A Blossom server in memory that requires a signed authorization for each upload and deletion.
pub async fn blossom() -> anyhow::Result<String> {
    blossom_on(0).await
}

/// The Blossom server of `blossom` on `port` of the loopback address; port 0 is a free port.
pub async fn blossom_on(port: u16) -> anyhow::Result<String> {
    serve(port, |url| {
        BlobServer::new_with_auth(MemoryBackend::new(), url).router()
    })
    .await
}

/// The Blossom server of `blossom` that answers each deletion with 503 until the refusal ends.
pub async fn blossom_refusing_deletions() -> anyhow::Result<(String, Refusal)> {
    let refusal = Refusal::new();
    let active = refusal.clone();
    let url = serve(0, move |url| {
        BlobServer::new_with_auth(MemoryBackend::new(), url)
            .router()
            .layer(middleware::from_fn(move |request: Request, next: Next| {
                let refused = request.method() == Method::DELETE && active.is_active();
                async move {
                    if refused {
                        StatusCode::SERVICE_UNAVAILABLE.into_response()
                    } else {
                        next.run(request).await
                    }
                }
            }))
    })
    .await?;
    Ok((url, refusal))
}

/// A server that answers each download with `blob`, whatever hash the request names.
pub async fn false_blossom(blob: &'static [u8]) -> anyhow::Result<String> {
    serve(0, |_| {
        Router::new().route("/{sha256}", axum::routing::get(move || async move { blob }))
    })
    .await
}

/// Runs the relay of the builder, with the event size limit of the tests.
async fn run(builder: LocalRelayBuilder) -> anyhow::Result<LocalRelay> {
    let relay = builder.max_event_size(RELAY_EVENT_LIMIT).build();
    relay.run().await?;
    Ok(relay)
}

/// Serves the router of `server`, which takes the URL of the server, on `port` of the loopback address; port 0 is a
/// free port.
async fn serve(port: u16, server: impl FnOnce(&str) -> Router) -> anyhow::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let url = format!("http://{}", listener.local_addr()?);
    let router = server(&url);
    tokio::spawn(async move { axum::serve(listener, router).await });
    Ok(url)
}

/// A refusal of a test server, active from its start until the test ends it.
#[derive(Clone, Debug)]
pub struct Refusal(Arc<AtomicBool>);

impl Refusal {
    fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    /// Lets the server take what it refused.
    pub fn end(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    fn is_active(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Refuses each event of the kind while the refusal is active.
#[derive(Debug)]
struct RefuseKind {
    kind: Kind,
    refusal: Refusal,
}

impl WritePolicy for RefuseKind {
    fn admit_event<'a>(
        &'a self,
        event: &'a Event,
        _addr: &'a SocketAddr,
    ) -> Pin<Box<dyn Future<Output = WritePolicyResult> + Send + 'a>> {
        let refused = event.kind == self.kind && self.refusal.is_active();
        Box::pin(async move {
            if refused {
                WritePolicyResult::reject(
                    MachineReadablePrefix::Blocked,
                    "the test refuses the kind",
                )
            } else {
                WritePolicyResult::Accept
            }
        })
    }
}

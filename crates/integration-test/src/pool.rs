//! A Nostr relay and a Blossom server in this process, for the tests and the benchmarks of the intent pools.

use std::net::Ipv4Addr;

use axum::Router;
use blossom_rs::{BlobServer, MemoryBackend};
use nostr_sdk::local_relay::{LocalRelay, LocalRelayBuilder};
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

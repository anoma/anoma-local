//! A Nostr relay and a Blossom server in this process, for the tests and the benchmarks of the intent pools.

use axum::Router;
use blossom_rs::{BlobServer, MemoryBackend};
use nostr_sdk::local_relay::LocalRelay;
use tokio::net::TcpListener;

/// The largest event that the relay takes, a common limit of public relays.
pub const RELAY_EVENT_LIMIT: usize = 64 * 1024;

pub async fn relay() -> anyhow::Result<LocalRelay> {
    let relay = LocalRelay::builder()
        .max_event_size(RELAY_EVENT_LIMIT)
        .build();
    relay.run().await?;
    Ok(relay)
}

/// A Blossom server in memory that requires a signed authorization for each upload and deletion.
pub async fn blossom() -> anyhow::Result<String> {
    serve(|url| BlobServer::new_with_auth(MemoryBackend::new(), url).router()).await
}

/// A server that answers each download with `blob`, whatever hash the request names.
pub async fn false_blossom(blob: &'static [u8]) -> anyhow::Result<String> {
    serve(|_| Router::new().route("/{sha256}", axum::routing::get(move || async move { blob })))
        .await
}

/// Serves the router of `server`, which takes the URL of the server, on a free port.
async fn serve(server: impl FnOnce(&str) -> Router) -> anyhow::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    let router = server(&url);
    tokio::spawn(async move { axum::serve(listener, router).await });
    Ok(url)
}

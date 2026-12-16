//! Runs a Nostr relay and a Blossom server in this process until it stops, and prints their pool locator, for the
//! manual walk-through of an intent pool on anvil: `local_pool [<relay port> <Blossom port>]`, by default 7777 and
//! 3000. Both keep their data in memory only, so a stop removes all submissions and announcements.

use anoma_integration_test::pool;
use anyhow::{Context, bail};

/// The ports of the walk-through in `specs/002-intent-infrastructure/quickstart.md`.
const PORTS: [u16; 2] = [7777, 3000];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [relay_port, blossom_port] = match arguments.as_slice() {
        [] => PORTS,
        [relay, blossom] => [
            relay
                .parse()
                .context("the relay port is a number up to 65535")?,
            blossom
                .parse()
                .context("the Blossom port is a number up to 65535")?,
        ],
        _ => bail!("usage: local_pool [<relay port> <Blossom port>]"),
    };
    let relay = pool::relay_on(relay_port).await?;
    let blossom = pool::blossom_on(blossom_port).await?;
    println!("{}@{blossom}", relay.url().await);
    std::future::pending::<()>().await;
    Ok(())
}

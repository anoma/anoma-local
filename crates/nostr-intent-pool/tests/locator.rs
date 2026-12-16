//! The locator of a pool, as the `--pool` option of the commands gives it: its relays, separated by commas, then `@`
//! and its Blossom server.

use anoma_nostr_intent_pool::{LocatorError, PoolLocator};
use anyhow::Context;

#[test]
fn from_str_reads_the_relays_and_the_blossom_server_and_to_string_gives_the_locator_again()
-> anyhow::Result<()> {
    let text = "ws://127.0.0.1:7777,wss://relay.example@http://127.0.0.1:3000";

    let locator: PoolLocator = text.parse()?;

    assert_eq!(
        locator
            .relays
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["ws://127.0.0.1:7777", "wss://relay.example"]
    );
    assert_eq!(locator.blossom_server, "http://127.0.0.1:3000");
    assert_eq!(locator.to_string(), text);
    Ok(())
}

#[test]
fn from_str_errors_on_a_locator_with_no_blossom_server_no_relay_or_a_relay_that_is_not_a_url()
-> anyhow::Result<()> {
    let cases = [
        ("ws://127.0.0.1:7777", LocatorError::NoBlossomServer),
        ("ws://127.0.0.1:7777@", LocatorError::NoBlossomServer),
        ("@http://127.0.0.1:3000", LocatorError::NoRelay),
        (
            "ws://127.0.0.1:7777,relay@http://127.0.0.1:3000",
            LocatorError::Relay("relay".to_owned()),
        ),
    ];
    for (text, expected) in cases {
        let error = text
            .parse::<PoolLocator>()
            .err()
            .with_context(|| format!("{text} reads as a locator"))?;
        assert_eq!(error, expected, "{text}");
    }
    Ok(())
}

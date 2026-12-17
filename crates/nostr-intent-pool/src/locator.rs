//! The locator of a pool: its relays, separated by commas, then `@` and its Blossom server. It is the `pool` of each
//! receipt of the pool, and the value of the `--pool` option of the commands.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use nostr::types::{RelayUrl, Url};

/// The relays and the Blossom server of a pool. Two locators are equal if they have the same set of relays and the same
/// Blossom server, with the URLs in their normal form.
#[derive(Clone, Debug)]
pub struct PoolLocator {
    pub relays: Vec<RelayUrl>,
    pub blossom_server: String,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LocatorError {
    #[error("the pool has no Blossom server: give <RELAYS>@<BLOSSOM>")]
    NoBlossomServer,
    #[error("the pool has no relay: give <RELAYS>@<BLOSSOM>")]
    NoRelay,
    #[error("the relay {0} of the pool is not a URL")]
    Relay(String),
}

impl FromStr for PoolLocator {
    type Err = LocatorError;

    fn from_str(text: &str) -> Result<Self, LocatorError> {
        let (relays, blossom_server) = text
            .rsplit_once('@')
            .filter(|(_, blossom_server)| !blossom_server.is_empty())
            .ok_or(LocatorError::NoBlossomServer)?;
        if relays.is_empty() {
            return Err(LocatorError::NoRelay);
        }
        let relays = relays
            .split(',')
            .map(|relay| RelayUrl::parse(relay).map_err(|_| LocatorError::Relay(relay.to_owned())))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            relays,
            blossom_server: blossom_server.to_owned(),
        })
    }
}

impl PoolLocator {
    /// The set of the relays, and the Blossom server without a trailing slash, with each URL in its normal form.
    fn normal_form(&self) -> (BTreeSet<&RelayUrl>, String) {
        let blossom_server = Url::parse(&self.blossom_server)
            .map_or_else(|_| self.blossom_server.clone(), String::from);
        (
            self.relays.iter().collect(),
            blossom_server.trim_end_matches('/').to_owned(),
        )
    }
}

impl PartialEq for PoolLocator {
    fn eq(&self, other: &Self) -> bool {
        self.normal_form() == other.normal_form()
    }
}

impl Eq for PoolLocator {}

impl fmt::Display for PoolLocator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let relays: Vec<String> = self.relays.iter().map(ToString::to_string).collect();
        write!(formatter, "{}@{}", relays.join(","), self.blossom_server)
    }
}

//! The locator of a pool: its relays, separated by commas, then `@` and its Blossom server. It is the `pool` of each
//! receipt of the pool, and the value of the `--pool` option of the commands.

use std::fmt;
use std::str::FromStr;

use nostr::types::RelayUrl;

/// The relays and the Blossom server of a pool.
#[derive(Clone, Debug, PartialEq, Eq)]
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

impl fmt::Display for PoolLocator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let relays: Vec<String> = self.relays.iter().map(ToString::to_string).collect();
        write!(formatter, "{}@{}", relays.join(","), self.blossom_server)
    }
}

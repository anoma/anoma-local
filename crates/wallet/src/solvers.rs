//! The solver announcements of the wallet (research D8).

use anoma_intent_pool::IntentPool;

use crate::chain::ChainReader;
use crate::resolver::KeyStateReader;
use crate::store::{StoreTx, WalletStore};
use crate::{Error, Wallet, transact};

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The sequence number of the next announcement of the identity as a solver: 0 at first, then one more each time.
    /// The store keeps the last one, so the number grows after a restart and after an announcement that no pool took.
    pub fn next_announcement_sequence_number(&mut self, identity: u32) -> Result<u64, Error> {
        self.identity(identity)?;
        transact(&mut self.store, |tx| {
            let next = tx
                .announcement_sequence_number(identity)?
                .map_or(0, |last| last + 1);
            tx.set_announcement_sequence_number(identity, next)?;
            Ok(next)
        })
    }
}

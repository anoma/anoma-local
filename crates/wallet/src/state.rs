//! The chain state and the key events that the store holds, for a service that runs on the wallet of its identity, such
//! as the solver service (002 D7). Each read gives the state of the last scan.

use std::collections::BTreeSet;

use anoma_arm::Fr;
use anoma_arm::belt::Belt;
use anoma_intent_pool::IntentPool;

use crate::chain::ChainReader;
use crate::resolver::KeyStateReader;
use crate::store::{KeyEventRecord, StoreTx, WalletStore};
use crate::{Error, Wallet, transact};

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The nullifiers on the settlement chain.
    pub fn nullifiers(&mut self) -> Result<BTreeSet<Fr>, Error> {
        transact(&mut self.store, |tx| Ok(tx.nullifiers()?))
    }

    /// The latest root of the commitment tree of the settlement chain.
    pub fn commitment_tree_root(&mut self) -> Result<Fr, Error> {
        let commitments = transact(&mut self.store, |tx| Ok(tx.commitments()?))?;
        let mut belt = Belt::default();
        belt.append(&commitments).map_err(Error::prover)?;
        Ok(belt.root())
    }

    /// The key events of an identity with their keys, by sequence number.
    pub fn key_events(&mut self, identity: u32) -> Result<Vec<KeyEventRecord>, Error> {
        self.identity(identity)?;
        transact(&mut self.store, |tx| Ok(tx.key_events(identity)?))
    }
}

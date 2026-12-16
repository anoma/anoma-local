//! The issuer identity and the mint of its tokens (FR-018, FR-019). An issuer identity is identity 0 of its own phrase,
//! with the owner key of role 5 and a zero next key digest, so no key event can follow its inception and the kind of
//! its tokens never changes.

use std::sync::Arc;

use alloy::primitives::{B256, Bytes};
use anoma_arm::Fr;
use anoma_arm::belt::Belt;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_intent_pool::{IntentPool, Submission, SubmissionType};
use anoma_prover::action::{Membership, ResourceWitness};
use anoma_prover::resource_logic::ResourceLogic;
use anoma_token::TokenLogic;
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::chain::{ChainCursor, ChainReader};
use crate::derivation::RecoveryPhrase;
use crate::identity::{IdentifierString, KeyEvent};
use crate::resolver::KeyStateReader;
use crate::store::{
    Carried, IdentityKind, IdentityRecord, KeyEventRecord, KeyEventState, StoreTx, TransactionKind,
    TransactionRecord, TransactionState, WalletStore,
};
use crate::submissions::SentSubmission;
use crate::transaction::{Fee, Output, current_key_event, prove_consumed_with_fee, token};
use crate::{Error, SolverChoice, Stop, TokenKind, Wallet, transact};

/// The warning of FR-019, which the wallet shows when it creates an issuer identity.
pub const ISSUER_WARNING: &str = "Keep the recovery phrase of the issuer identity secret. A thief who steals the issuer \
    key can mint tokens of its kind with no limit, and no rotation stops it: the issuer identity commits to no next key, \
    so its key never changes.";

/// A new issuer identity of the wallet: its index in the wallet, its identifier string with the inception, and the
/// warning of FR-019.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewIssuer {
    pub index: u32,
    pub identifier_string: IdentifierString,
    pub warning: &'static str,
}

/// A mint that the wallet put in its pools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentMint {
    /// The ID of the transaction in the wallet store.
    pub transaction: u64,
    pub submission: SentSubmission,
    /// The kind of the tokens of the issuer.
    pub kind: TokenKind,
    /// The commitment of the minted token.
    pub created: Fr,
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Creates the issuer identity of the phrase with the next free index of the wallet, and keeps its inception and its
    /// keys: those of issuer identity 0 of the phrase, with no next key (FR-018). It sends no transaction and keeps no
    /// copy of the phrase. The phrase must derive no other identity of the wallet, so that each issuer has its own
    /// phrase.
    pub fn create_issuer(&mut self, phrase: &RecoveryPhrase) -> Result<NewIssuer, Error> {
        let internal_identity = phrase.issuer_identity(0)?;
        let inception = KeyEvent::new(0, &internal_identity.external_identity(), B256::ZERO);
        let identities = self.identities()?;
        if let Some(issuer) = identities.iter().find(|record| {
            record.kind == IdentityKind::Issuer
                && record.inception.external_identity == inception.external_identity
        }) {
            return Err(Error::PhraseInUse {
                identity: issuer.index,
            });
        }
        if let Some(owner) = identities
            .iter()
            .find(|record| record.kind == IdentityKind::Owner)
            && phrase
                .internal_identity(owner.index, 0)?
                .external_identity()
                .to_contract()
                == owner.inception.external_identity
        {
            return Err(Error::PhraseInUse {
                identity: owner.index,
            });
        }
        let index = identities
            .iter()
            .map(|record| record.index.saturating_add(1))
            .max()
            .unwrap_or(0);
        let identifier = inception.identifier(&self.parts.home);
        let identity = IdentityRecord {
            index,
            kind: IdentityKind::Issuer,
            identifier,
            inception: inception.clone(),
            sequence_number: 0,
            has_code: false,
        };
        // The inception needs no signature: the identifier commits to it.
        let key_event = KeyEventRecord {
            identity: index,
            key_event: inception.clone(),
            internal_identity,
            derivation_secret: phrase.derivation_secret(0, 0)?,
            signature: Bytes::new(),
            state: KeyEventState::Signed,
        };
        transact(&mut self.store, |tx| {
            tx.put_identity(&identity)?;
            Ok(tx.put_key_event(&key_event)?)
        })?;
        Ok(NewIssuer {
            index,
            identifier_string: IdentifierString {
                home_chain_id: self.parts.home.chain_id,
                identifier,
                inception: Some(inception),
            },
            warning: ISSUER_WARNING,
        })
    }

    /// Mints `quantity` tokens of the kind of the issuer identity `issuer` for the current external identity of `to`,
    /// and leaves `fee` tokens of that kind for the solver. The action consumes an ephemeral token of the quantity and
    /// the fee, which the issuer key signs, with the root of the commitments that the wallet holds, so that its root
    /// shows no mint. The wallet proves the leaf proofs and puts the partial transaction in each pool, with the fee
    /// payload for the chosen solvers.
    pub async fn mint(
        &mut self,
        issuer: u32,
        to: &IdentifierString,
        quantity: u128,
        fee: u128,
        choice: &SolverChoice,
    ) -> Result<SentMint, Error> {
        let payload_keys = self.payload_keys(choice).await?;
        let consumed_quantity = quantity
            .checked_add(fee)
            .ok_or(Error::MintOverflow { quantity, fee })?;
        let (signer, root) = transact(&mut self.store, |tx| {
            let record = tx
                .identities()?
                .into_iter()
                .find(|record| record.index == issuer)
                .ok_or(Stop::Wallet(Error::UnknownIdentity { identity: issuer }))?;
            if record.kind != IdentityKind::Issuer {
                return Err(Stop::Wallet(Error::NotIssuer { identity: issuer }));
            }
            let key_events = tx.key_events(issuer)?;
            let signer = current_key_event(&key_events, issuer)?
                .internal_identity
                .clone();
            let mut belt = Belt::default();
            belt.append(&tx.commitments()?)
                .map_err(|error| Stop::Wallet(Error::prover(error)))?;
            Ok((signer, belt.root()))
        })?;
        let receiver = self.resolve(to).await?.external_identity;
        let issuer_identity = signer.external_identity();
        let kind = TokenKind {
            logic_ref: self
                .parts
                .prover
                .verification_key(anoma_token::CIRCUIT)
                .map_err(Error::prover)?
                .hash,
            label_ref: issuer_identity.owner_key_hash(),
        };
        let source = NullifierKey(Fr::rand(&mut OsRng));
        let ephemeral = Resource {
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            value_ref: issuer_identity.owner_key_hash(),
            quantity: consumed_quantity,
            nonce: Fr::rand(&mut OsRng),
            nullifier_key_commitment: source.commitment(),
            is_ephemeral: true,
            rand_seed: Fr::rand(&mut OsRng),
        };
        let logic: Arc<dyn ResourceLogic> = Arc::new(TokenLogic {
            signer: Some(Arc::new(signer.owner_signing_key().clone())),
        });
        let consumed =
            ResourceWitness::consumed(ephemeral, logic, source, Membership::Ephemeral { root });
        let output = Output {
            resource: token(kind, quantity, &receiver),
            receiver: receiver.grumpkin_public_keys(),
        };
        let partial = prove_consumed_with_fee(
            self.parts.prover.as_ref(),
            vec![consumed],
            &[output],
            Fee {
                kind,
                quantity: fee,
            },
            &payload_keys,
        )?;
        let created = partial.created[0].commitment();
        let start = ChainCursor::start(self.parts.deployment.deployment_block);
        let mut record = transact(&mut self.store, |tx| {
            let record = TransactionRecord {
                id: tx
                    .transactions()?
                    .iter()
                    .map(|transaction| transaction.id.saturating_add(1))
                    .max()
                    .unwrap_or(0),
                kind: TransactionKind::Mint,
                // The ephemeral token is no resource of the wallet.
                consumed: Vec::new(),
                created: vec![created],
                fee_kind: kind,
                fee_quantity: fee,
                sent_at_block: tx.chain_cursor()?.unwrap_or(start).next_block,
                expires_at: u64::MAX,
                state: TransactionState::Proved,
            };
            tx.put_transaction(&record)?;
            Ok(record)
        })?;
        let submitted = self
            .send(
                &Submission::new(partial.actions),
                SubmissionType::Fee,
                choice,
                Carried::Transaction(record.id),
            )
            .await;
        (record.state, record.expires_at) = match &submitted {
            Ok(sent) => (TransactionState::InPool, sent.expires_at),
            Err(_) => (TransactionState::Failed, u64::MAX),
        };
        transact(&mut self.store, |tx| Ok(tx.put_transaction(&record)?))?;
        Ok(SentMint {
            transaction: record.id,
            submission: submitted?,
            kind,
            created,
        })
    }
}

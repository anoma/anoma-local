//! The transfers and moves of the wallet, as partial transactions that leave a fee (D8). The device makes only the leaf
//! proofs of each action: the compliance proof and the logic proofs. The solver makes the step, root and wrap proofs
//! (constitution IV).

use std::collections::BTreeMap;
use std::sync::Arc;

use alloy::primitives::U256;
use anoma_arm::action::MAX_RESOURCES;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::belt::{Belt, MembershipPath};
use anoma_arm::resource::Resource;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys};
use anoma_intent::FeePayload;
use anoma_intent_pool::{IntentPool, Receipt, Submission, SubmissionType};
use anoma_prover::action::{self, ActionWitness, Membership, ProvedAction, ResourceWitness};
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::resource_logic::ResourceLogic;
use anoma_token::TokenLogic;
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::chain::{ChainCursor, ChainReader};
use crate::identity::{ExternalIdentity, IdentifierString, InternalIdentity};
use crate::resolver::KeyStateReader;
use crate::store::{
    Carried, FeePolicy, IntentRecord, IntentState, KeyEventRecord, KeyEventState, ResourceRecord,
    ResourceState, StoreTx, TransactionKind, TransactionRecord, TransactionState, WalletStore,
};
use crate::submissions::{SentSubmission, add_payload};
use crate::{Error, SolverChoice, Stop, TokenKind, Wallet, transact};

/// A token of the wallet that a partial transaction consumes, and what opens it.
#[derive(Clone, Debug)]
pub struct Spend {
    pub resource: Resource,
    /// The keys of the external identity that owns the token: its owner key signs the action, and its nullifier key
    /// opens the token.
    pub owner: InternalIdentity,
    /// The path of the commitment of the token in the commitment tree.
    pub path: MembershipPath,
}

impl Spend {
    /// The witness of the consumed token, whose logic signs with the owner key.
    pub(crate) fn witness(&self) -> ResourceWitness {
        let logic: Arc<dyn ResourceLogic> = Arc::new(TokenLogic {
            signer: Some(Arc::new(self.owner.owner_signing_key().clone())),
        });
        ResourceWitness::consumed(
            self.resource,
            logic,
            self.owner.nullifier_key(),
            Membership::Persistent(self.path.clone()),
        )
    }
}

/// A token that a partial transaction creates, and the public keys with which its receiver finds it.
#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub resource: Resource,
    pub receiver: GrumpkinPublicKeys,
}

/// The kind and the quantity of the fee that a partial transaction leaves for the solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fee {
    pub kind: TokenKind,
    pub quantity: u128,
}

/// A partial transaction that the device proved, and that leaves a fee.
#[derive(Clone, Debug)]
pub struct PartialWithFee {
    /// The actions with their leaf proofs, as the pool gets them.
    pub actions: Vec<ProvedAction>,
    /// The fee payload that the first created resource carries for the solver.
    pub fee: FeePayload,
    /// The created resources with the nonces of the action, in the order of the outputs.
    pub created: Vec<Resource>,
    /// The nullifiers of the consumed resources, in the order of the spends.
    pub nullifiers: Vec<Fr>,
}

/// The quantities of a kind, apart for each state of its resources (data-model, Resource).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Balance {
    pub unspent: u128,
    /// An open intent, a move or a transfer consumes them.
    pub reserved: u128,
    pub spent: u128,
    /// Another transaction put their nullifiers on chain.
    pub spent_by_other: u128,
}

/// A transfer that the wallet put in its pools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentTransfer {
    /// The ID of the transaction in the wallet store.
    pub transaction: u64,
    pub submission: SentSubmission,
    /// The commitments of the created resources: the token for the receiver, then the change.
    pub created: Vec<Fr>,
}

/// Proves on the device one action that consumes the spends and creates the outputs, in this order. The quantity of
/// each kind that the spends consume must be the quantity that the outputs create, plus the fee for the kind of the
/// fee. Each created resource carries a discovery payload for its receiver, and the first also carries the fee payload
/// for each of `payload_keys`.
pub fn prove_with_fee(
    prover: &(dyn CircuitProver + Send + Sync),
    spends: &[Spend],
    outputs: &[Output],
    fee: Fee,
    payload_keys: &[GrumpkinPublicKeys],
) -> Result<PartialWithFee, Error> {
    check_balance(spends, outputs, fee)?;
    prove_consumed_with_fee(
        prover,
        spends.iter().map(Spend::witness).collect(),
        outputs,
        fee,
        payload_keys,
    )
}

/// Proves on the device one action that consumes the witnesses and creates the outputs, as `prove_with_fee` does. The
/// caller checks that the consumed quantities are the created quantities plus the fee.
pub(crate) fn prove_consumed_with_fee(
    prover: &(dyn CircuitProver + Send + Sync),
    consumed: Vec<ResourceWitness>,
    outputs: &[Output],
    fee: Fee,
    payload_keys: &[GrumpkinPublicKeys],
) -> Result<PartialWithFee, Error> {
    if outputs.is_empty() {
        return Err(Error::NoCreatedResource);
    }
    let rcv = Scalar::rand(&mut OsRng);
    let created_logic: Arc<dyn ResourceLogic> = Arc::new(TokenLogic::default());
    let resources =
        consumed
            .into_iter()
            .chain(outputs.iter().map(|output| {
                ResourceWitness::created(output.resource, Arc::clone(&created_logic))
            }))
            .collect();
    let mut witness = ActionWitness::new(resources, rcv).map_err(Error::prover)?;
    let payload = FeePayload {
        logic_ref: fee.kind.logic_ref,
        label_ref: fee.kind.label_ref,
        quantity: fee.quantity,
        rcv_total: rcv,
    };
    for (index, (created, output)) in witness.created_mut().zip(outputs).enumerate() {
        created.app_data = GrumpkinDiscovery
            .app_data(
                &output.receiver,
                &created.resource.to_fields(),
                DeletionCriterion::Never,
            )
            .map_err(Error::discovery)?;
        if index == 0 {
            add_payload(&mut created.app_data, &payload.to_fields(), payload_keys)?;
        }
    }
    let nullifiers = witness
        .resources
        .iter()
        .filter(|resource| resource.is_consumed())
        .map(|resource| resource.tag())
        .collect::<Result<_, _>>()
        .map_err(Error::prover)?;
    let partial = action::prove(&Forward(prover), &witness).map_err(Error::prover)?;
    Ok(PartialWithFee {
        actions: partial.actions,
        fee: payload,
        created: witness.created().map(|created| created.resource).collect(),
        nullifiers,
    })
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Proves the partial transaction on the device with the prover of the wallet, with the fee payload for the chosen
    /// solvers, and puts its actions in each pool. Returns the receipt of each pool and the partial transaction. It
    /// keeps no record, and fails if a pool refuses the submission.
    pub async fn send_with_fee(
        &mut self,
        spends: &[Spend],
        outputs: &[Output],
        fee: Fee,
        choice: &SolverChoice,
    ) -> Result<(Vec<Receipt<P::SubmissionId>>, PartialWithFee), Error> {
        let partial = prove_with_fee(
            self.parts.prover.as_ref(),
            spends,
            outputs,
            fee,
            &self.payload_keys(choice).await?,
        )?;
        let (receipts, refused) = self
            .put_in_pools(&Submission::new(partial.actions.clone()))
            .await?;
        if let Some((_, error)) = refused.into_iter().next() {
            return Err(error);
        }
        Ok((receipts, partial))
    }
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The kind of the tokens that the issuer of the identifier string issues: the token logic, and the hash of the
    /// owner key of the issuer as the label ref (contracts/cli.md, `<ISSUER>`).
    pub async fn token_kind(&self, issuer: &IdentifierString) -> Result<TokenKind, Error> {
        let key_state = self.resolve(issuer).await?;
        let logic_ref = self
            .parts
            .prover
            .verification_key(anoma_token::CIRCUIT)
            .map_err(Error::prover)?
            .hash;
        Ok(TokenKind {
            logic_ref,
            label_ref: key_state.external_identity.owner_key_hash(),
        })
    }

    /// The quantity of each kind, apart for each state, of the resources of `identity`, or of all identities if it is
    /// `None`. A sum that needs more than 128 bits is `u128::MAX`. An identity that the wallet does not have gives
    /// `UnknownIdentity`.
    pub fn balances(
        &mut self,
        identity: Option<u32>,
    ) -> Result<BTreeMap<TokenKind, Balance>, Error> {
        let resources = transact(&mut self.store, |tx| {
            if let Some(identity) = identity
                && !tx
                    .identities()?
                    .iter()
                    .any(|record| record.index == identity)
            {
                return Err(Stop::Wallet(Error::UnknownIdentity { identity }));
            }
            Ok(tx.resources()?)
        })?;
        let mut balances: BTreeMap<TokenKind, Balance> = BTreeMap::new();
        for record in resources {
            if identity.is_some_and(|identity| identity != record.owner.identity) {
                continue;
            }
            let balance = balances.entry(kind_of(&record.resource)).or_default();
            let sum = match record.state {
                ResourceState::Unspent => &mut balance.unspent,
                ResourceState::Reserved => &mut balance.reserved,
                ResourceState::Spent => &mut balance.spent,
                ResourceState::SpentByOther => &mut balance.spent_by_other,
            };
            *sum = sum.saturating_add(record.resource.quantity);
        }
        Ok(balances)
    }

    /// Sends `quantity` of `kind` from the identity `from` to the identifier string `to`, with the fee for the solver
    /// (FR-007, FR-008, FR-013). The wallet resolves `to`, consumes the unspent resources of the published and the
    /// unpublished external identities of `from` with the largest quantities first, creates the token for the current
    /// external identity of `to` and the change for the latest external identity of `from`, and puts the partial
    /// transaction in each pool, with the fee payload for the chosen solvers. The consumed resources are reserved until
    /// the transaction settles or fails.
    pub async fn transfer(
        &mut self,
        from: u32,
        to: &IdentifierString,
        kind: TokenKind,
        quantity: u128,
        fee: Fee,
        choice: &SolverChoice,
    ) -> Result<SentTransfer, Error> {
        let payload_keys = self.payload_keys(choice).await?;
        let receiver = self.resolve(to).await?.external_identity;
        let plan = transact(&mut self.store, |tx| {
            plan_transfer(tx, from, kind, quantity, fee)
        })?;
        let mut outputs = vec![Output {
            resource: token(kind, quantity, &receiver),
            receiver: receiver.grumpkin_public_keys(),
        }];
        let change_owner = plan.change_owner.external_identity();
        for (kind, change) in &plan.change {
            outputs.push(Output {
                resource: token(*kind, *change, &change_owner),
                receiver: change_owner.grumpkin_public_keys(),
            });
        }
        let needed = plan.spends.len() + outputs.len();
        if needed > MAX_RESOURCES {
            return Err(Error::TooManyResources {
                needed,
                max: MAX_RESOURCES,
            });
        }
        let partial = prove_with_fee(
            self.parts.prover.as_ref(),
            &plan.spends,
            &outputs,
            fee,
            &payload_keys,
        )?;
        let consumed: Vec<Fr> = plan
            .spends
            .iter()
            .map(|spend| spend.resource.commitment())
            .collect();
        let created: Vec<Fr> = partial.created.iter().map(Resource::commitment).collect();
        let (transaction, submission) = self
            .submit_partial(
                TransactionKind::Transfer,
                &consumed,
                &created,
                fee,
                partial.actions,
                choice,
            )
            .await?;
        Ok(SentTransfer {
            transaction,
            submission,
            created,
        })
    }

    /// Puts each move in each pool, in order, with the fee payload for the chosen solvers (FR-012, FR-013). Each move
    /// consumes its resources, which can be reserved by an open intent or by an earlier move of the same resources, and
    /// creates for each kind the quantity less the fee for the published external identity of the current key event.
    /// The wallet checks all moves before it sends the first. An open intent that offers a moved resource is void when a
    /// pool takes the move.
    pub async fn send_moves(
        &mut self,
        moves: &[Move],
        choice: &SolverChoice,
    ) -> Result<Vec<SentMove>, Error> {
        let payload_keys = self.payload_keys(choice).await?;
        let plans = transact(&mut self.store, |tx| {
            moves
                .iter()
                .map(|planned| plan_move(tx, planned))
                .collect::<Result<Vec<_>, _>>()
        })?;
        let mut sent = Vec::with_capacity(plans.len());
        for (planned, plan) in moves.iter().zip(&plans) {
            let sent_move = self.send_move(planned, plan, &payload_keys, choice).await?;
            transact(&mut self.store, |tx| {
                void_intents_offering(tx, &sent_move.consumed)
            })?;
            sent.push(sent_move);
        }
        Ok(sent)
    }

    /// Proves the move of the plan on the device, with the fee payload for `payload_keys`, the keys of `choice`, and
    /// puts it in each pool.
    pub(crate) async fn send_move(
        &mut self,
        planned: &Move,
        plan: &MovePlan,
        payload_keys: &[GrumpkinPublicKeys],
        choice: &SolverChoice,
    ) -> Result<SentMove, Error> {
        let partial = prove_with_fee(
            self.parts.prover.as_ref(),
            &plan.spends,
            &plan.outputs,
            planned.fee,
            payload_keys,
        )?;
        let consumed: Vec<Fr> = plan
            .spends
            .iter()
            .map(|spend| spend.resource.commitment())
            .collect();
        let created: Vec<Fr> = partial.created.iter().map(Resource::commitment).collect();
        let (transaction, submission) = self
            .submit_partial(
                TransactionKind::Move,
                &consumed,
                &created,
                planned.fee,
                partial.actions,
                choice,
            )
            .await?;
        Ok(SentMove {
            transaction,
            submission,
            consumed,
            created,
        })
    }

    /// Sets the fee of a move of one resource of `kind`, which the rotation and the scan take for the moves that they
    /// make (FR-013).
    pub fn set_fee_policy(&mut self, kind: TokenKind, fee: u128) -> Result<(), Error> {
        transact(&mut self.store, |tx| {
            Ok(tx.put_fee_policy(&FeePolicy {
                kind,
                quantity: fee,
            })?)
        })
    }

    /// The fee policies, by kind.
    pub fn fee_policies(&mut self) -> Result<Vec<FeePolicy>, Error> {
        transact(&mut self.store, |tx| Ok(tx.fee_policies()?))
    }

    /// The resources that a key of an earlier key event can still spend, and the resources that someone else spent
    /// first (FR-015).
    pub fn exposed_resources(&mut self) -> Result<ExposedResources, Error> {
        transact(&mut self.store, |tx| {
            let mut exposure = ExposedResources::default();
            let current = current_sequence_numbers(tx)?;
            for record in tx.resources()? {
                match record.state {
                    ResourceState::SpentByOther => exposure.spent_by_other.push(record),
                    ResourceState::Unspent | ResourceState::Reserved
                        if current
                            .get(&record.owner.identity)
                            .is_some_and(|&current| record.owner.sequence_number < current) =>
                    {
                        exposure.exposed.push(record);
                    }
                    ResourceState::Unspent | ResourceState::Reserved | ResourceState::Spent => {}
                }
            }
            Ok(exposure)
        })
    }

    /// The transactions of the wallet, by ID.
    pub fn transactions(&mut self) -> Result<Vec<TransactionRecord>, Error> {
        transact(&mut self.store, |tx| Ok(tx.transactions()?))
    }

    /// The resources of the wallet, by commitment.
    pub fn resources(&mut self) -> Result<Vec<ResourceRecord>, Error> {
        transact(&mut self.store, |tx| Ok(tx.resources()?))
    }

    /// Keeps the partial transaction as proved and reserves its consumed resources, then puts its actions in each pool,
    /// with a submission record for the chosen solvers. The wallet keeps the expiry of the pool entries. If no pool
    /// takes it, the transaction fails and its consumed resources are free again. Returns the ID in the store and the
    /// sent submission.
    async fn submit_partial(
        &mut self,
        kind: TransactionKind,
        consumed: &[Fr],
        created: &[Fr],
        fee: Fee,
        actions: Vec<ProvedAction>,
        choice: &SolverChoice,
    ) -> Result<(u64, SentSubmission), Error> {
        let start = ChainCursor::start(self.parts.deployment.deployment_block);
        let mut record = transact(&mut self.store, |tx| {
            let record = TransactionRecord {
                id: tx
                    .transactions()?
                    .iter()
                    .map(|transaction| transaction.id.saturating_add(1))
                    .max()
                    .unwrap_or(0),
                kind,
                consumed: consumed.to_vec(),
                created: created.to_vec(),
                fee_kind: fee.kind,
                fee_quantity: fee.quantity,
                sent_at_block: tx.chain_cursor()?.unwrap_or(start).next_block,
                // The pools state the expiry when they take the transaction.
                expires_at: 0,
                state: TransactionState::Proved,
            };
            tx.put_transaction(&record)?;
            set_states(tx, consumed, ResourceState::Reserved)?;
            Ok(record)
        })?;
        let submitted = self
            .send(
                &Submission::new(actions),
                SubmissionType::Fee,
                choice,
                Carried::Transaction(record.id),
            )
            .await;
        match &submitted {
            Ok(sent) => {
                record.state = TransactionState::InPool;
                record.expires_at = sent.expires_at;
            }
            Err(_) => record.state = TransactionState::Failed,
        }
        transact(&mut self.store, |tx| {
            tx.put_transaction(&record)?;
            if record.state == TransactionState::Failed {
                release(tx, consumed)?;
            }
            Ok(())
        })?;
        Ok((record.id, submitted?))
    }
}

/// A move of resources of one identity to the published external identity of its current key event (FR-012).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    /// The commitments of the consumed resources.
    pub consumed: Vec<Fr>,
    /// The fee for the solver, which the move takes from the consumed quantity of the kind of the fee.
    pub fee: Fee,
}

/// A move that the wallet put in its pools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentMove {
    /// The ID of the transaction in the wallet store.
    pub transaction: u64,
    pub submission: SentSubmission,
    /// The commitments of the consumed resources, with no duplicate.
    pub consumed: Vec<Fr>,
    /// The commitments of the created resources: one for each kind with a quantity above zero after the fee.
    pub created: Vec<Fr>,
}

/// A resource of an earlier key that the wallet did not move, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnmovedResource {
    pub commitment: Fr,
    pub kind: TokenKind,
    pub reason: UnmovedReason,
}

/// Why the wallet did not move a resource of an earlier key. The user can send a move with `send_moves`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnmovedReason {
    /// Its kind has no fee policy.
    NoFeePolicy,
    /// The fee policy of its kind is not below its quantity, so the move would create nothing.
    FeeNotBelowQuantity { fee: u128 },
    /// The wallet could not prove the move or put it in the pool.
    NotSent { error: String },
}

/// The resources that an earlier key can still spend, and the resources that someone else spent first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExposedResources {
    /// The unspent and the reserved resources of the key events before the current one.
    pub exposed: Vec<ResourceRecord>,
    /// The resources whose nullifier another transaction put on chain first.
    pub spent_by_other: Vec<ResourceRecord>,
}

/// The spends and the outputs of a move.
pub(crate) struct MovePlan {
    spends: Vec<Spend>,
    outputs: Vec<Output>,
}

/// Checks the move and finds what it consumes and creates: the consumed resources must be of the wallet, of one
/// identity, and not spent.
pub(crate) fn plan_move<T: StoreTx>(tx: &T, planned: &Move) -> Result<MovePlan, Stop<T::Error>> {
    let resources = tx.resources()?;
    let mut records: Vec<ResourceRecord> = Vec::with_capacity(planned.consumed.len());
    for &commitment in &planned.consumed {
        if records.iter().any(|record| record.commitment == commitment) {
            continue;
        }
        let record = resources
            .iter()
            .find(|record| record.commitment == commitment)
            .ok_or(Stop::Wallet(Error::UnknownResource { commitment }))?;
        if matches!(
            record.state,
            ResourceState::Spent | ResourceState::SpentByOther
        ) {
            return Err(Stop::Wallet(Error::ResourceSpent { commitment }));
        }
        if let Some(first) = records.first()
            && first.owner.identity != record.owner.identity
        {
            return Err(Stop::Wallet(Error::MixedIdentities {
                first: first.owner.identity,
                other: record.owner.identity,
            }));
        }
        records.push(record.clone());
    }
    let Some(identity) = records.first().map(|record| record.owner.identity) else {
        return Err(Stop::Wallet(Error::EmptyMove));
    };
    let key_events = key_events(tx, identity)?;
    let owner = current_key_event(&key_events, identity)?
        .internal_identity
        .external_identity();
    // The sums of many quantities of 128 bits can need more bits.
    let mut sums: BTreeMap<TokenKind, U256> = BTreeMap::new();
    for record in &records {
        *sums.entry(kind_of(&record.resource)).or_default() += U256::from(record.resource.quantity);
    }
    let fee = U256::from(planned.fee.quantity);
    let available = sums.get(&planned.fee.kind).copied().unwrap_or_default();
    if available < fee {
        return Err(Stop::Wallet(Error::InsufficientFunds {
            kind: planned.fee.kind,
            needed: planned.fee.quantity,
            available: u128::try_from(available).unwrap_or(u128::MAX),
        }));
    }
    let mut outputs = Vec::with_capacity(sums.len());
    for (kind, sum) in sums {
        let quantity = if kind == planned.fee.kind {
            sum - fee
        } else {
            sum
        };
        if quantity == U256::ZERO {
            continue;
        }
        let quantity = u128::try_from(quantity).map_err(|_| {
            Stop::Wallet(Error::Surplus {
                kind,
                quantity: u128::MAX,
            })
        })?;
        outputs.push(Output {
            resource: token(kind, quantity, &owner),
            receiver: owner.grumpkin_public_keys(),
        });
    }
    let needed = records.len() + outputs.len();
    if needed > MAX_RESOURCES {
        return Err(Stop::Wallet(Error::TooManyResources {
            needed,
            max: MAX_RESOURCES,
        }));
    }
    Ok(MovePlan {
        spends: spends(tx, &key_events, &records)?,
        outputs,
    })
}

/// The sequence number of the current key event of each identity.
pub(crate) fn current_sequence_numbers<T: StoreTx>(
    tx: &T,
) -> Result<BTreeMap<u32, u64>, Stop<T::Error>> {
    let mut current = BTreeMap::new();
    for identity in tx.identities()? {
        let key_events = tx.key_events(identity.index)?;
        if let Ok(record) = current_key_event::<T::Error>(&key_events, identity.index) {
            current.insert(identity.index, record.key_event.sequence_number);
        }
    }
    Ok(current)
}

/// Makes void each open intent that offers one of the resources, and returns their IDs.
pub(crate) fn void_intents_offering<T: StoreTx>(
    tx: &mut T,
    commitments: &[Fr],
) -> Result<Vec<u64>, Stop<T::Error>> {
    let mut voided = Vec::new();
    for intent in tx.intents()? {
        if intent.state == IntentState::Open
            && intent
                .offered
                .iter()
                .any(|offered| commitments.contains(offered))
        {
            voided.push(intent.id);
            tx.put_intent(&IntentRecord {
                state: IntentState::Void,
                ..intent
            })?;
        }
    }
    Ok(voided)
}

/// Sets the resources unspent again, except those that another proved transaction, another transaction in the pool or
/// an open intent consumes.
fn release<T: StoreTx>(tx: &mut T, commitments: &[Fr]) -> Result<(), Stop<T::Error>> {
    let mut reserving: Vec<Fr> = tx
        .transactions()?
        .into_iter()
        .filter(|transaction| {
            matches!(
                transaction.state,
                TransactionState::Proved | TransactionState::InPool
            )
        })
        .flat_map(|transaction| transaction.consumed)
        .collect();
    reserving.extend(
        tx.intents()?
            .into_iter()
            .filter(|intent| intent.state == IntentState::Open)
            .flat_map(|intent| intent.offered),
    );
    let freed: Vec<Fr> = commitments
        .iter()
        .copied()
        .filter(|commitment| !reserving.contains(commitment))
        .collect();
    set_states(tx, &freed, ResourceState::Unspent)
}

/// The resources that a transfer consumes, the change of each kind, and the keys of the change.
struct TransferPlan {
    spends: Vec<Spend>,
    change: BTreeMap<TokenKind, u128>,
    change_owner: InternalIdentity,
}

/// Selects for each kind that the transfer needs the unspent resources of `from`.
fn plan_transfer<T: StoreTx>(
    tx: &mut T,
    from: u32,
    kind: TokenKind,
    quantity: u128,
    fee: Fee,
) -> Result<TransferPlan, Stop<T::Error>> {
    let key_events = key_events(tx, from)?;
    let change_owner = current_key_event(&key_events, from)?
        .internal_identity
        .clone();
    // The sums of many quantities of 128 bits can need more bits.
    let mut needs: BTreeMap<TokenKind, U256> = BTreeMap::new();
    *needs.entry(kind).or_default() += U256::from(quantity);
    *needs.entry(fee.kind).or_default() += U256::from(fee.quantity);
    let candidates = tx
        .resources()?
        .into_iter()
        .filter(|record| record.owner.identity == from && record.state == ResourceState::Unspent)
        .collect();
    let (selected, change) = select(candidates, &needs).map_err(Stop::Wallet)?;
    Ok(TransferPlan {
        spends: spends(tx, &key_events, &selected)?,
        change,
        change_owner,
    })
}

/// The key events of identity `from`, or `UnknownIdentity` if the wallet has no such identity.
pub(crate) fn key_events<T: StoreTx>(
    tx: &T,
    from: u32,
) -> Result<Vec<KeyEventRecord>, Stop<T::Error>> {
    if !tx
        .identities()?
        .iter()
        .any(|identity| identity.index == from)
    {
        return Err(Stop::Wallet(Error::UnknownIdentity { identity: from }));
    }
    Ok(tx.key_events(from)?)
}

/// The current key event of identity `from`: the latest one that is not superseded.
pub(crate) fn current_key_event<E>(
    key_events: &[KeyEventRecord],
    from: u32,
) -> Result<&KeyEventRecord, Stop<E>> {
    key_events
        .iter()
        .filter(|record| record.state != KeyEventState::Superseded)
        .max_by_key(|record| record.key_event.sequence_number)
        .ok_or(Stop::Wallet(Error::UnknownIdentity { identity: from }))
}

/// Selects from `candidates`, for each kind of `needs`, the resources with the largest quantities first until they
/// cover the need. Returns the selected resources and the change of each kind whose resources exceed the need.
pub(crate) fn select(
    mut candidates: Vec<ResourceRecord>,
    needs: &BTreeMap<TokenKind, U256>,
) -> Result<(Vec<ResourceRecord>, BTreeMap<TokenKind, u128>), Error> {
    candidates.sort_by_key(|record| std::cmp::Reverse(record.resource.quantity));
    let saturated = |sum: U256| u128::try_from(sum).unwrap_or(u128::MAX);
    let mut selected = Vec::new();
    let mut change = BTreeMap::new();
    for (&kind, &need) in needs {
        let mut sum = U256::ZERO;
        for record in candidates
            .iter()
            .filter(|record| kind_of(&record.resource) == kind)
        {
            if sum >= need {
                break;
            }
            sum += U256::from(record.resource.quantity);
            selected.push(record.clone());
        }
        if sum < need {
            return Err(Error::InsufficientFunds {
                kind,
                needed: saturated(need),
                available: saturated(sum),
            });
        }
        if sum > need {
            // The change is less than the quantity of the last selected resource, so it fits in 128 bits.
            change.insert(kind, saturated(sum - need));
        }
    }
    Ok((selected, change))
}

/// The spends of the resources: the keys of the external identity that owns each, published or unpublished, and its
/// path in the commitment tree that the store holds.
pub(crate) fn spends<T: StoreTx>(
    tx: &T,
    key_events: &[KeyEventRecord],
    records: &[ResourceRecord],
) -> Result<Vec<Spend>, Stop<T::Error>> {
    let commitments = tx.commitments()?;
    let mut belt = Belt::default();
    belt.append(&commitments)
        .map_err(|error| Stop::Wallet(Error::prover(error)))?;
    let mut spends = Vec::with_capacity(records.len());
    for record in records {
        let key_event = key_events
            .iter()
            .find(|key_event| key_event.key_event.sequence_number == record.owner.sequence_number)
            .ok_or(Stop::Wallet(Error::UnknownIdentity {
                identity: record.owner.identity,
            }))?;
        let owner = match record.owner.unpublished {
            None => key_event.internal_identity.clone(),
            Some(index) => key_event
                .derivation_secret
                .unpublished_identity(index)
                .map_err(|error| Stop::Wallet(error.into()))?,
        };
        let index = commitments
            .iter()
            .position(|commitment| *commitment == record.commitment)
            .ok_or(Stop::Wallet(Error::NotOnChain {
                commitment: record.commitment,
            }))?;
        spends.push(Spend {
            resource: record.resource,
            owner,
            path: belt
                .path(index)
                .map_err(|error| Stop::Wallet(Error::prover(error)))?,
        });
    }
    Ok(spends)
}

/// Sets the state of the resources with the commitments.
pub(crate) fn set_states<T: StoreTx>(
    tx: &mut T,
    commitments: &[Fr],
    state: ResourceState,
) -> Result<(), Stop<T::Error>> {
    for record in tx.resources()? {
        if commitments.contains(&record.commitment) {
            tx.put_resource(&ResourceRecord { state, ..record })?;
        }
    }
    Ok(())
}

/// A token of `quantity` of `kind` that `owner` can find and spend, with a random seed. The action sets its nonce.
pub(crate) fn token(kind: TokenKind, quantity: u128, owner: &ExternalIdentity) -> Resource {
    Resource {
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        value_ref: owner.owner_key_hash(),
        quantity,
        nonce: Fr::from(0u64),
        nullifier_key_commitment: owner.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::rand(&mut OsRng),
    }
}

pub(crate) fn kind_of(resource: &Resource) -> TokenKind {
    TokenKind {
        logic_ref: resource.logic_ref,
        label_ref: resource.label_ref,
    }
}

/// Checks that the spends consume of each kind what the outputs create, plus the fee for the kind of the fee.
fn check_balance(spends: &[Spend], outputs: &[Output], fee: Fee) -> Result<(), Error> {
    // The sums of many quantities of 128 bits can need more bits.
    let mut kinds: BTreeMap<TokenKind, (U256, U256)> = BTreeMap::new();
    for spend in spends {
        kinds.entry(kind_of(&spend.resource)).or_default().0 += U256::from(spend.resource.quantity);
    }
    for output in outputs {
        kinds.entry(kind_of(&output.resource)).or_default().1 +=
            U256::from(output.resource.quantity);
    }
    kinds.entry(fee.kind).or_default().1 += U256::from(fee.quantity);
    let saturated = |sum: U256| u128::try_from(sum).unwrap_or(u128::MAX);
    for (kind, (consumed, needed)) in kinds {
        if needed > consumed {
            return Err(Error::InsufficientFunds {
                kind,
                needed: saturated(needed),
                available: saturated(consumed),
            });
        }
        if consumed > needed {
            return Err(Error::Surplus {
                kind,
                quantity: saturated(consumed - needed),
            });
        }
    }
    Ok(())
}

/// Forwards to the shared prover of the wallet, because `action::prove` takes a prover of a known size.
pub(crate) struct Forward<'a>(pub(crate) &'a (dyn CircuitProver + Send + Sync));

impl CircuitProver for Forward<'_> {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        self.0.verification_key(circuit)
    }

    fn prove(
        &self,
        circuit: &str,
        inputs: &CircuitInputs,
        target: Target,
    ) -> Result<Proof, CircuitError> {
        self.0.prove(circuit, inputs, target)
    }

    fn verify(
        &self,
        circuit: &str,
        key: &VerificationKey,
        proof: &[Fr],
        public_inputs: &[Fr],
        target: Target,
    ) -> Result<(), CircuitError> {
        self.0.verify(circuit, key, proof, public_inputs, target)
    }
}

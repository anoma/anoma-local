//! The partial transaction with a fee (D8): the device proves the leaf proofs of the action, and the first created
//! resource carries the fee payload for the solver.

mod common;

use std::sync::Arc;

use anoma_arm::Fr;
use anoma_arm::belt::MembershipPath;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent::FeePayload;
use anoma_intent_pool::{IntentPool, MemoryIntentPool, PooledSubmission, Submission};
use anoma_prover::circuit_prover::Target;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::InternalIdentity;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::transaction::{Fee, Output, Spend};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use common::RecordingProver;

/// A wallet with a recording prover, the owner of the spent token, and the keys of the receiver and of the solver.
struct Setup {
    wallet: Wallet<
        MemoryStore,
        anoma_wallet::resolver::MemoryKeyStateReader,
        anoma_wallet::chain::MemoryChainReader,
        MemoryIntentPool,
    >,
    prover: Arc<RecordingProver>,
    owner: InternalIdentity,
    receiver: GrumpkinSecretKeys,
    solver: GrumpkinSecretKeys,
    /// The choice of `solver`.
    choice: SolverChoice,
    kind: TokenKind,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let prover = Arc::new(RecordingProver::default());
        let solver = GrumpkinSecretKeys::random();
        let wallet = Wallet::create(MemoryStore::default(), common::parts(prover.clone())).await?;
        Ok(Self {
            wallet,
            prover,
            owner: RecoveryPhrase::generate().internal_identity(0, 0)?,
            receiver: GrumpkinSecretKeys::random(),
            choice: SolverChoice::keys(solver.public_keys()),
            solver,
            kind: TokenKind {
                logic_ref: common::token_logic_ref(),
                label_ref: Fr::from(5u64),
            },
        })
    }

    /// A token of the owner of `quantity` of the kind.
    fn spend(&self, quantity: u128) -> Spend {
        Spend {
            resource: Resource {
                logic_ref: self.kind.logic_ref,
                label_ref: self.kind.label_ref,
                value_ref: self.owner.external_identity().owner_key_hash(),
                quantity,
                nonce: Fr::from(1u64),
                nullifier_key_commitment: self.owner.nullifier_key().commitment(),
                is_ephemeral: false,
                rand_seed: Fr::from(2u64),
            },
            owner: self.owner.clone(),
            path: MembershipPath::default(),
        }
    }

    /// A token of `quantity` of `kind` for the receiver.
    fn output(&self, kind: TokenKind, quantity: u128, rand_seed: u64) -> Output {
        Output {
            resource: Resource {
                logic_ref: kind.logic_ref,
                label_ref: kind.label_ref,
                value_ref: Fr::from(3u64),
                quantity,
                nonce: Fr::from(0u64),
                nullifier_key_commitment: NullifierKey(Fr::from(4u64)).commitment(),
                is_ephemeral: false,
                rand_seed: Fr::from(rand_seed),
            },
            receiver: self.receiver.public_keys(),
        }
    }

    fn fee(&self, quantity: u128) -> Fee {
        Fee {
            kind: self.kind,
            quantity,
        }
    }

    async fn pooled(
        &self,
    ) -> anyhow::Result<Vec<PooledSubmission<anoma_intent_pool::MemorySubmissionId>>> {
        Ok(self.wallet.parts().pools[0].submissions().await?)
    }
}

#[tokio::test]
async fn send_with_fee_pools_a_partial_transaction_whose_delta_is_the_fee_plus_the_rcv_sum()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let outputs = [
        setup.output(setup.kind, 7, 8),
        setup.output(setup.kind, 2, 9),
    ];
    let (spend, fee) = (setup.spend(10), setup.fee(1));
    let (receipts, partial) = setup
        .wallet
        .send_with_fee(&[spend], &outputs, fee, &setup.choice)
        .await?;
    let [receipt] = &receipts[..] else {
        anyhow::bail!("the one pool gives one receipt: {receipts:?}")
    };

    let pooled: Vec<(_, Submission)> = setup
        .pooled()
        .await?
        .into_iter()
        .map(|pooled| (pooled.id, pooled.submission))
        .collect();
    assert_eq!(
        pooled,
        [(receipt.id, Submission::new(partial.actions.clone()))]
    );
    assert_eq!(
        partial.fee,
        FeePayload {
            logic_ref: setup.kind.logic_ref,
            label_ref: setup.kind.label_ref,
            quantity: 1,
            rcv_total: partial.fee.rcv_total,
        }
    );
    assert!(
        partial.fee.check(&partial.actions).is_ok(),
        "the delta is the fee plus the rcv sum"
    );
    assert_eq!(
        partial
            .created
            .iter()
            .map(|created| created.quantity)
            .collect::<Vec<_>>(),
        [7, 2]
    );
    assert_eq!(partial.nullifiers.len(), 1);

    let [action] = partial.actions.as_slice() else {
        anyhow::bail!("one action")
    };
    let [consumed, first, second] = action.action.resources.as_slice() else {
        anyhow::bail!("three resources")
    };
    assert_eq!(consumed.tag, partial.nullifiers[0]);
    let fee_plaintexts = GrumpkinDiscovery
        .discover(&first.app_data, &setup.solver)
        .ok_or_else(|| anyhow::anyhow!("the solver finds the fee payload"))?;
    assert_eq!(
        fee_plaintexts.len(),
        1,
        "the solver finds only the fee payload"
    );
    assert_eq!(FeePayload::from_fields(&fee_plaintexts[0])?, partial.fee);
    assert_eq!(
        GrumpkinDiscovery.discover(&second.app_data, &setup.solver),
        None,
        "only the first created resource carries the fee payload"
    );
    for (instance, created) in [first, second].into_iter().zip(&partial.created) {
        assert_eq!(instance.tag, created.commitment());
        let found = GrumpkinDiscovery
            .discover(&instance.app_data, &setup.receiver)
            .ok_or_else(|| anyhow::anyhow!("the receiver finds its token"))?;
        assert_eq!(found, [created.to_fields().to_vec()]);
    }
    Ok(())
}

#[tokio::test]
async fn send_with_fee_makes_only_leaf_proofs_on_the_device() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let outputs = [setup.output(setup.kind, 9, 8)];
    let (spend, fee) = (setup.spend(10), setup.fee(1));
    let (_, partial) = setup
        .wallet
        .send_with_fee(&[spend], &outputs, fee, &setup.choice)
        .await?;

    let proofs = setup.prover.proofs();
    assert_eq!(
        proofs,
        [
            ("compliance_2".to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
        ],
        "the device makes the compliance proof and a logic proof for each resource, and no step or root proof"
    );
    assert_eq!(partial.actions[0].logic_proofs.len(), 2);
    Ok(())
}

#[tokio::test]
async fn send_with_fee_with_less_than_the_outputs_and_the_fee_gives_insufficient_funds()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let outputs = [
        setup.output(setup.kind, 7, 8),
        setup.output(setup.kind, 2, 9),
    ];
    let (spend, fee) = (setup.spend(10), setup.fee(2));
    let sent = setup
        .wallet
        .send_with_fee(&[spend], &outputs, fee, &setup.choice)
        .await;
    assert!(
        matches!(sent, Err(Error::InsufficientFunds { kind, needed: 11, available: 10 }) if kind == setup.kind),
        "{sent:?}"
    );

    let other = TokenKind {
        label_ref: Fr::from(6u64),
        ..setup.kind
    };
    let outputs = [setup.output(setup.kind, 9, 8), setup.output(other, 3, 9)];
    let (spend, fee) = (setup.spend(10), setup.fee(1));
    let sent = setup
        .wallet
        .send_with_fee(&[spend], &outputs, fee, &setup.choice)
        .await;
    assert!(
        matches!(sent, Err(Error::InsufficientFunds { kind, needed: 3, available: 0 }) if kind == other),
        "{sent:?}"
    );
    assert_eq!(setup.prover.proofs(), [], "the wallet proves nothing");
    assert_eq!(setup.pooled().await?, [], "the wallet sends nothing");
    Ok(())
}

#[tokio::test]
async fn send_with_fee_with_more_than_the_outputs_and_the_fee_gives_surplus() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    let outputs = [setup.output(setup.kind, 7, 8)];
    let (spend, fee) = (setup.spend(10), setup.fee(1));
    let sent = setup
        .wallet
        .send_with_fee(&[spend], &outputs, fee, &setup.choice)
        .await;
    assert!(
        matches!(sent, Err(Error::Surplus { kind, quantity: 2 }) if kind == setup.kind),
        "{sent:?}"
    );
    assert_eq!(setup.pooled().await?, []);
    Ok(())
}

#[tokio::test]
async fn send_with_fee_with_no_output_gives_no_created_resource() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (spend, fee) = (setup.spend(1), setup.fee(1));
    let sent = setup
        .wallet
        .send_with_fee(&[spend], &[], fee, &setup.choice)
        .await;
    assert!(matches!(sent, Err(Error::NoCreatedResource)), "{sent:?}");
    Ok(())
}

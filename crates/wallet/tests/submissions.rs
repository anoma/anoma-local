//! The tests of the submission records on the memory chains and pools (research D9, D10): the payloads for the chosen
//! solvers and the open keys, a receipt for each pool, and the states that the scan derives from the chain.

mod common;

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::resource::Resource;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent::{FeePayload, IntentPayload};
use anoma_intent_pool::{
    IntentPool, ManualClock, MemoryIntentPool, MemorySubmissionId, PooledSubmission, Receipt,
    SolverAnnouncement, Submission, SubmissionType,
};
use anoma_prover::action::ProvedAction;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::intents::{CreatedIntent, Tokens};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::scan::ScanReport;
use anoma_wallet::store::{
    Carried, MemoryStore, SubmissionRecord, SubmissionState, TransactionState,
};
use anoma_wallet::submissions::{Disclosed, open_disclosure};
use anoma_wallet::transaction::Fee;
use anoma_wallet::{Error, SolverChoice, SolverRef, TokenKind, Wallet};
use anyhow::Context;
use common::RecordingProver;

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, TestPool>;

/// The apples of the token of identity 0, which each intent offers.
const OFFER: u128 = 5;

/// A wallet with identity 0, a token of `OFFER` apples for it, and two pools, with a handle to its chain.
struct Setup {
    wallet: TestWallet,
    chain: MemoryChainReader,
    solver: GrumpkinSecretKeys,
}

impl Setup {
    async fn new(pools: Vec<TestPool>) -> anyhow::Result<Self> {
        let parts = common::parts_with_pools(Arc::new(RecordingProver::default()), pools);
        let chain = parts.chain.clone();
        let phrase = RecoveryPhrase::generate();
        let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
        wallet.create_identity(&phrase)?;
        let owner = phrase.internal_identity(0, 0)?.external_identity();
        let token = Resource {
            logic_ref: apple().logic_ref,
            label_ref: apple().label_ref,
            value_ref: owner.owner_key_hash(),
            quantity: OFFER,
            nonce: Fr::from(1u64),
            nullifier_key_commitment: owner.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::from(2u64),
        };
        common::receive(&chain, &token, &owner.grumpkin_public_keys())?;
        wallet.scan().await?;
        Ok(Self {
            wallet,
            chain,
            solver: GrumpkinSecretKeys::random(),
        })
    }

    /// A setup with two pools that take each submission.
    async fn two_pools() -> anyhow::Result<Self> {
        Self::new(vec![TestPool::taking(), TestPool::taking()]).await
    }

    /// The choice of the solver of the setup.
    fn choice(&self) -> SolverChoice {
        SolverChoice::keys(self.solver.public_keys())
    }

    /// An intent that offers the token for a banana.
    async fn intent(&mut self, choice: &SolverChoice) -> Result<CreatedIntent, Error> {
        let (offer, want) = (
            Tokens {
                kind: apple(),
                quantity: OFFER,
            },
            Tokens {
                kind: banana(),
                quantity: 1,
            },
        );
        self.wallet
            .create_intent(0, offer, want, None, None, choice)
            .await
    }

    fn record(&mut self, blob_hash: [u8; 32]) -> anyhow::Result<SubmissionRecord> {
        self.wallet
            .submissions()?
            .into_iter()
            .find(|record| record.blob_hash == blob_hash)
            .context("the wallet keeps a record of the submission")
    }

    /// The submissions of each pool.
    async fn pooled(&self) -> anyhow::Result<Vec<Vec<PooledSubmission<MemorySubmissionId>>>> {
        let mut pooled = Vec::new();
        for pool in &self.wallet.parts().pools {
            pooled.push(pool.submissions().await?);
        }
        Ok(pooled)
    }

    /// The actions of the submission in the first pool.
    async fn actions(&self, blob_hash: [u8; 32]) -> anyhow::Result<Vec<ProvedAction>> {
        self.pooled()
            .await?
            .remove(0)
            .into_iter()
            .find(|pooled| pooled.submission.blob_hash() == blob_hash)
            .map(|pooled| pooled.submission.actions)
            .context("the first pool has the submission")
    }
}

fn apple() -> TokenKind {
    TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(5u64),
    }
}

fn banana() -> TokenKind {
    TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(6u64),
    }
}

fn cherry() -> TokenKind {
    TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(7u64),
    }
}

/// The intent payloads in the app data of the created resources of the actions that `keys` reads.
fn payloads(
    actions: &[ProvedAction],
    keys: &GrumpkinSecretKeys,
) -> Vec<IntentPayload<anoma_discovery::GrumpkinPublicKeys>> {
    actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .filter(|resource| !resource.is_consumed)
        .filter_map(|resource| GrumpkinDiscovery.discover(&resource.app_data, keys))
        .flatten()
        .filter_map(|fields| IntentPayload::from_fields(&fields).ok())
        .collect()
}

/// The fee payloads in the app data of the created resources of the actions that `keys` reads.
fn fee_payloads(actions: &[ProvedAction], keys: &GrumpkinSecretKeys) -> Vec<FeePayload> {
    actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .filter(|resource| !resource.is_consumed)
        .filter_map(|resource| GrumpkinDiscovery.discover(&resource.app_data, keys))
        .flatten()
        .filter_map(|fields| FeePayload::from_fields(&fields).ok())
        .collect()
}

#[tokio::test]
async fn create_intent_with_an_empty_solver_choice_gives_no_solver_and_sends_nothing()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;

    let created = setup.intent(&SolverChoice::default()).await;

    assert!(matches!(created, Err(Error::NoSolver)), "{created:?}");
    assert_eq!(setup.wallet.submissions()?, []);
    assert_eq!(setup.pooled().await?, [vec![], vec![]]);
    assert_eq!(setup.wallet.intents()?, [], "the wallet reserves nothing");
    Ok(())
}

#[tokio::test]
async fn create_intent_puts_the_submission_in_each_pool_and_keeps_a_receipt_of_each()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();

    let created = setup.intent(&choice).await?;

    assert_eq!(created.submission.refused, []);
    let record = setup.record(created.submission.blob_hash)?;
    let pooled = setup.pooled().await?;
    assert_eq!(
        record.receipts.len(),
        pooled.len(),
        "one receipt for each pool"
    );
    for (receipt, pooled) in record.receipts.iter().zip(&pooled) {
        let [pooled] = &pooled[..] else {
            anyhow::bail!("each pool holds the intent: {pooled:?}")
        };
        assert_eq!(
            MemoryIntentPool::id_from_bytes(&receipt.id),
            Some(pooled.id),
            "the receipt holds the id of the pool"
        );
        assert_eq!(pooled.submission.to_blob(), record.blob);
        assert_eq!(receipt.expires_at, pooled.expires_at);
    }
    let blob_hash = Submission::from_blob(&record.blob)
        .context("the record holds the blob")?
        .blob_hash();
    assert_eq!(
        SubmissionRecord {
            receipts: Vec::new(),
            ..record.clone()
        },
        SubmissionRecord {
            blob_hash,
            blob: record.blob.clone(),
            submission_type: SubmissionType::Intent,
            is_open: false,
            solvers: choice.solvers,
            receipts: Vec::new(),
            state: SubmissionState::Open,
            created_at: record.created_at,
            settlement: None,
            carries: Carried::Intent(created.intent),
        }
    );
    assert_eq!(
        created.submission.expires_at,
        record
            .receipts
            .iter()
            .map(|receipt| receipt.expires_at)
            .max()
            .unwrap_or_default()
    );
    Ok(())
}

#[tokio::test]
async fn transfer_puts_its_partial_transaction_in_each_pool_with_a_record_of_type_fee_that_carries_it()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let to = setup.wallet.identifier_string(0).await?;

    let sent = setup
        .wallet
        .transfer(
            0,
            &to,
            apple(),
            1,
            Fee {
                kind: apple(),
                quantity: 1,
            },
            &choice,
        )
        .await?;

    let record = setup.record(sent.submission.blob_hash)?;
    assert_eq!(
        (
            record.submission_type,
            record.is_open,
            &record.solvers,
            record.state,
            record.carries
        ),
        (
            SubmissionType::Fee,
            false,
            &choice.solvers,
            SubmissionState::Open,
            Carried::Transaction(sent.transaction)
        )
    );
    let pooled = setup.pooled().await?;
    assert_eq!(
        record.receipts.len(),
        pooled.len(),
        "one receipt for each pool"
    );
    for pooled in &pooled {
        let [pooled] = &pooled[..] else {
            anyhow::bail!("each pool holds the transfer: {pooled:?}")
        };
        assert_eq!(pooled.submission.to_blob(), record.blob);
    }
    let transaction = setup
        .wallet
        .transactions()?
        .into_iter()
        .find(|transaction| transaction.id == sent.transaction)
        .context("the wallet keeps the transfer")?;
    assert_eq!(
        (transaction.state, transaction.expires_at),
        (TransactionState::InPool, sent.submission.expires_at),
        "the transaction leaves the pools with its last receipt"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_encrypts_the_payload_to_each_chosen_solver_and_to_the_open_keys_if_open()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let other = GrumpkinSecretKeys::random();
    let choice = SolverChoice {
        solvers: [&setup.solver, &other]
            .map(|keys| SolverRef::Keys(keys.public_keys()))
            .into(),
        open: true,
    };

    let created = setup.intent(&choice).await?;

    let actions = setup.actions(created.submission.blob_hash).await?;
    for keys in [&setup.solver, &other, &GrumpkinSecretKeys::open()] {
        assert_eq!(
            payloads(&actions, keys).len(),
            1,
            "each chosen key reads the payload"
        );
    }
    assert_eq!(payloads(&actions, &GrumpkinSecretKeys::random()), []);
    let intent = actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .find(|resource| !resource.is_consumed)
        .context("the intent is the first created resource")?;
    assert_eq!(
        intent.app_data.discovery_payload.len(),
        choice.solvers.len() + 1,
        "one discovery blob for each solver and one for the open keys"
    );
    assert!(
        [
            &intent.app_data.discovery_payload,
            &intent.app_data.resource_payload
        ]
        .into_iter()
        .flatten()
        .all(|blob| blob.deletion_criterion == DeletionCriterion::Immediately),
        "the verifier emits no event for the payloads"
    );
    Ok(())
}

#[tokio::test]
async fn cancel_intent_with_an_open_choice_sends_a_move_whose_fee_payload_the_open_keys_read()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let created = setup.intent(&choice).await?;
    let open = SolverChoice {
        solvers: Vec::new(),
        open: true,
    };

    let sent = setup.wallet.cancel_intent(created.intent, 1, &open).await?;

    assert_eq!(sent.consumed, created.offered);
    let record = setup.record(sent.submission.blob_hash)?;
    assert_eq!(
        (record.submission_type, record.is_open, record.carries),
        (
            SubmissionType::Fee,
            true,
            Carried::Transaction(sent.transaction)
        )
    );
    let actions = setup.actions(sent.submission.blob_hash).await?;
    let fees: Vec<_> = fee_payloads(&actions, &GrumpkinSecretKeys::open())
        .into_iter()
        .map(|fee| (fee.logic_ref, fee.label_ref, fee.quantity))
        .collect();
    assert_eq!(fees, [(apple().logic_ref, apple().label_ref, 1)]);
    assert_eq!(
        fee_payloads(&actions, &setup.solver),
        [],
        "the solver of the intent is not chosen for the move"
    );
    Ok(())
}

#[tokio::test]
async fn a_submission_record_has_no_solver_only_if_it_is_open() -> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let open = SolverChoice {
        solvers: Vec::new(),
        open: true,
    };

    let created = setup.intent(&open).await?;

    let record = setup.record(created.submission.blob_hash)?;
    assert!(record.is_open && record.solvers.is_empty());
    let actions = setup.actions(created.submission.blob_hash).await?;
    assert_eq!(payloads(&actions, &GrumpkinSecretKeys::open()).len(), 1);
    Ok(())
}

#[tokio::test]
async fn create_intent_keeps_the_receipt_of_each_pool_that_takes_it_and_names_each_pool_that_refuses_it()
-> anyhow::Result<()> {
    let mut setup = Setup::new(vec![TestPool::refusing(), TestPool::taking()]).await?;
    let choice = setup.choice();

    let created = setup.intent(&choice).await?;

    let [(0, error)] = &created.submission.refused[..] else {
        anyhow::bail!("pool 0 refuses: {:?}", created.submission.refused)
    };
    assert!(error.contains(REFUSAL), "{error}");
    let record = setup.record(created.submission.blob_hash)?;
    assert_eq!(record.receipts.len(), 1);
    Ok(())
}

#[tokio::test]
async fn create_intent_that_each_pool_refuses_keeps_no_record() -> anyhow::Result<()> {
    let mut setup = Setup::new(vec![TestPool::refusing(), TestPool::refusing()]).await?;
    let choice = setup.choice();

    let created = setup.intent(&choice).await;

    assert!(matches!(created, Err(Error::Pool(_))), "{created:?}");
    assert_eq!(setup.wallet.submissions()?, []);
    Ok(())
}

#[tokio::test]
async fn scan_settles_a_submission_whose_commitments_are_on_chain_and_opens_it_again_after_a_reorg()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let created = setup.intent(&choice).await?;
    let blob_hash = created.submission.blob_hash;
    let actions = setup.actions(blob_hash).await?;
    let block = setup.chain.height();

    common::execute(
        &setup.chain,
        &actions
            .into_iter()
            .map(|proved| proved.action)
            .collect::<Vec<_>>(),
    );
    setup.wallet.scan().await?;

    let settled = setup.record(blob_hash)?;
    assert_eq!(settled.state, SubmissionState::Settled);
    let settlement = settled
        .settlement
        .context("a settled record has its settlement")?;
    assert_eq!(settlement.block, block);
    assert!(settlement.seen_at >= settled.created_at);
    setup.wallet.scan().await?;
    assert_eq!(
        setup.record(blob_hash)?.settlement,
        Some(settlement),
        "a later scan keeps the settlement"
    );

    setup.chain.remove_blocks(block);
    setup.chain.push_block(Vec::new(), Vec::new());
    assert!(setup.wallet.scan().await?.rewind.is_some());
    let reopened = setup.record(blob_hash)?;
    assert_eq!(
        (reopened.state, reopened.settlement),
        (SubmissionState::Open, None)
    );
    Ok(())
}

#[tokio::test]
async fn scan_voids_a_submission_when_a_nullifier_of_its_actions_is_on_chain_without_its_commitments()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let created = setup.intent(&choice).await?;
    let blob_hash = created.submission.blob_hash;
    let nullifier = setup.actions(blob_hash).await?[0]
        .action
        .nullifiers()
        .next()
        .context("the intent consumes the token")?;

    common::spend(&setup.chain, nullifier);
    setup.wallet.scan().await?;

    let record = setup.record(blob_hash)?;
    assert_eq!(
        (record.state, record.settlement),
        (SubmissionState::Void, None)
    );
    Ok(())
}

#[tokio::test]
async fn a_submission_record_shows_no_withdrawal_token_in_its_debug_output() -> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let created = setup.intent(&choice).await?;
    let record = setup.record(created.submission.blob_hash)?;

    let outputs = [
        format!("{record:?}"),
        format!("{created:?}"),
        format!("{:?}", setup.wallet.submissions()?),
    ];

    for receipt in &record.receipts {
        let token = receipt.withdrawal_token.as_bytes();
        for output in &outputs {
            assert!(!output.contains(&hex::encode(token)), "{output}");
            assert!(!output.contains(&format!("{token:?}")), "{output}");
        }
    }
    Ok(())
}

/// The error of a pool that refuses each submission.
const REFUSAL: &str = "the relay does not answer";

#[test]
fn open_disclosure_of_an_intent_names_the_terms_the_offer_the_receiver_and_the_fee() {
    let (offer, want, fee) = (
        Tokens {
            kind: apple(),
            quantity: OFFER,
        },
        Tokens {
            kind: banana(),
            quantity: 3,
        },
        Tokens {
            kind: cherry(),
            quantity: 2,
        },
    );

    let text = open_disclosure(&Disclosed::Intent {
        offer,
        want,
        fee: Some(fee),
    });

    for (item, tokens) in [("terms", want), ("offer", offer), ("fee", fee)] {
        let line = text
            .lines()
            .find(|line| line.contains(&format!("the {item}:")))
            .unwrap_or_else(|| panic!("the disclosure names no {item}: {text}"));
        assert!(
            line.contains(&tokens.quantity.to_string()) && line.contains(&tokens.kind.to_string()),
            "the {item} line does not name {} tokens of {}: {line}",
            tokens.quantity,
            tokens.kind
        );
    }
    assert!(text.contains("the receiver:"), "{text}");
    let no_fee = open_disclosure(&Disclosed::Intent {
        offer,
        want,
        fee: None,
    });
    assert!(no_fee.contains("the fee: none"), "{no_fee}");
}

#[test]
fn open_disclosure_of_a_fee_payload_names_the_fee_and_no_terms() {
    let fee = Tokens {
        kind: apple(),
        quantity: 2,
    };

    let text = open_disclosure(&Disclosed::Fee(fee));

    let line = text
        .lines()
        .find(|line| line.contains("the fee:"))
        .unwrap_or_else(|| panic!("the disclosure names no fee: {text}"));
    assert!(line.contains(&fee.quantity.to_string()) && line.contains(&fee.kind.to_string()));
    assert!(
        !text.contains("the terms:") && !text.contains("the offer:"),
        "{text}"
    );
}

#[tokio::test]
async fn resend_submission_puts_the_same_blob_in_each_pool_and_keeps_the_new_receipts()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let blob_hash = setup.intent(&choice).await?.submission.blob_hash;
    setup.wallet.withdraw_submission(blob_hash).await?;
    assert_eq!(
        setup.pooled().await?,
        [vec![], vec![]],
        "the premise is that each pool dropped the submission"
    );
    let earlier = setup.record(blob_hash)?.receipts;

    let resent = setup.wallet.resend_submission(blob_hash).await?;

    assert_eq!((resent.blob_hash, resent.refused), (blob_hash, vec![]));
    let record = setup.record(blob_hash)?;
    for pooled in setup.pooled().await? {
        let [copy] = pooled.as_slice() else {
            anyhow::bail!("each pool has one copy")
        };
        assert_eq!(copy.submission.to_blob(), record.blob);
    }
    assert_eq!(
        record.receipts.len(),
        2 * earlier.len(),
        "a new receipt for each pool"
    );
    assert_eq!(
        record.receipts[..earlier.len()],
        earlier,
        "the record keeps the earlier receipts"
    );
    assert_eq!(
        record.receipts[earlier.len()..]
            .iter()
            .map(|receipt| receipt.expires_at)
            .max(),
        Some(resent.expires_at)
    );
    assert_eq!(record.state, SubmissionState::Open);
    Ok(())
}

#[tokio::test]
async fn resend_submission_of_a_transfer_moves_the_expiry_of_the_transaction() -> anyhow::Result<()>
{
    let lifetime = common::POOL_LIFETIME;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    // The pool time is one lifetime behind, so the first copy expires now.
    let clock = ManualClock::new(now.saturating_sub(lifetime).as_secs());
    let mut setup = Setup::new(vec![TestPool {
        pool: MemoryIntentPool::with_clock(lifetime, clock.clone()),
        ..TestPool::taking()
    }])
    .await?;
    let choice = setup.choice();
    let to = setup.wallet.identifier_string(0).await?;
    let sent = setup
        .wallet
        .transfer(
            0,
            &to,
            apple(),
            1,
            Fee {
                kind: apple(),
                quantity: 1,
            },
            &choice,
        )
        .await?;
    let expired = |report: &ScanReport| {
        report
            .pending
            .iter()
            .find(|pending| pending.id == sent.transaction)
            .map(|pending| pending.expired)
    };
    assert_eq!(
        expired(&setup.wallet.scan().await?),
        Some(true),
        "the premise"
    );

    clock.advance(lifetime);
    setup
        .wallet
        .resend_submission(sent.submission.blob_hash)
        .await?;

    assert_eq!(expired(&setup.wallet.scan().await?), Some(false));
    Ok(())
}

#[tokio::test]
async fn resend_submission_of_a_settled_or_a_void_submission_gives_submission_closed()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let settled = setup.intent(&choice).await?.submission.blob_hash;
    let actions = setup.actions(settled).await?;
    common::execute(
        &setup.chain,
        &actions
            .into_iter()
            .map(|proved| proved.action)
            .collect::<Vec<_>>(),
    );
    setup.wallet.scan().await?;
    let mut setup_void = Setup::two_pools().await?;
    let void = setup_void.intent(&choice).await?.submission.blob_hash;
    let nullifier = setup_void.actions(void).await?[0]
        .action
        .nullifiers()
        .next()
        .context("the intent consumes the token")?;
    common::spend(&setup_void.chain, nullifier);
    setup_void.wallet.scan().await?;

    for (setup, blob_hash, state) in [
        (&mut setup, settled, SubmissionState::Settled),
        (&mut setup_void, void, SubmissionState::Void),
    ] {
        assert_eq!(setup.record(blob_hash)?.state, state, "the premise");
        let resent = setup.wallet.resend_submission(blob_hash).await;
        assert!(
            matches!(resent, Err(Error::SubmissionClosed { blob_hash: closed, state: got }) if closed == blob_hash && got == state),
            "{resent:?}"
        );
        assert!(
            setup
                .wallet
                .parts()
                .pools
                .iter()
                .all(|pool| pool.submits == 1),
            "the wallet puts it in no pool again"
        );
    }
    Ok(())
}

#[tokio::test]
async fn resend_and_withdraw_of_an_unknown_blob_hash_give_unknown_submission() -> anyhow::Result<()>
{
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let mut unknown = setup.intent(&choice).await?.submission.blob_hash;
    unknown[0] ^= 0xff;

    let resent = setup.wallet.resend_submission(unknown).await;
    let withdrawn = setup.wallet.withdraw_submission(unknown).await;

    for result in [resent.map(|_| ()), withdrawn.map(|_| ())] {
        assert!(
            matches!(result, Err(Error::UnknownSubmission { blob_hash }) if blob_hash == unknown),
            "{result:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn withdraw_submission_asks_each_pool_to_drop_it_and_keeps_it_open() -> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let blob_hash = setup.intent(&choice).await?.submission.blob_hash;
    let before = setup.record(blob_hash)?;

    let failed = setup.wallet.withdraw_submission(blob_hash).await?;

    assert_eq!(failed, []);
    assert_eq!(setup.pooled().await?, [vec![], vec![]]);
    assert_eq!(
        setup.record(blob_hash)?,
        before,
        "the record keeps its state and its receipts"
    );
    Ok(())
}

#[tokio::test]
async fn a_submission_left_a_pool_after_the_expiry_of_each_of_its_receipts_for_that_pool()
-> anyhow::Result<()> {
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let blob_hash = setup.intent(&choice).await?.submission.blob_hash;
    let record = setup.record(blob_hash)?;
    let expires_at = record
        .receipts
        .iter()
        .map(|receipt| receipt.expires_at)
        .max()
        .context("the record has receipts")?;
    let pools: Vec<&str> = record
        .receipts
        .iter()
        .map(|receipt| receipt.pool.as_str())
        .collect();

    assert_eq!(record.left_pools(expires_at), Vec::<&str>::new());
    let mut each_pool = pools.clone();
    each_pool.dedup();
    assert_eq!(record.left_pools(expires_at + 1), each_pool);
    Ok(())
}

#[tokio::test]
async fn no_operation_but_resend_submission_puts_a_submission_in_a_pool_again() -> anyhow::Result<()>
{
    let mut setup = Setup::two_pools().await?;
    let choice = setup.choice();
    let blob_hash = setup.intent(&choice).await?.submission.blob_hash;

    setup.wallet.scan().await?;
    setup.wallet.withdraw_submission(blob_hash).await?;
    setup.wallet.scan().await?;

    let submits = |setup: &Setup| -> Vec<usize> {
        setup
            .wallet
            .parts()
            .pools
            .iter()
            .map(|pool| pool.submits)
            .collect()
    };
    assert_eq!(submits(&setup), [1, 1]);
    setup.wallet.resend_submission(blob_hash).await?;
    assert_eq!(submits(&setup), [2, 2]);
    Ok(())
}

/// A memory pool that takes each submission or refuses each one, and counts the calls of `submit`.
#[derive(Debug)]
struct TestPool {
    pool: MemoryIntentPool,
    refuses: bool,
    submits: usize,
}

impl TestPool {
    fn taking() -> Self {
        Self {
            pool: MemoryIntentPool::new(common::POOL_LIFETIME),
            refuses: false,
            submits: 0,
        }
    }

    fn refusing() -> Self {
        Self {
            refuses: true,
            ..Self::taking()
        }
    }
}

impl IntentPool for TestPool {
    type SubmissionId = MemorySubmissionId;
    type Error = std::io::Error;

    fn lifetime(&self) -> Duration {
        self.pool.lifetime()
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        MemoryIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        MemoryIntentPool::id_from_bytes(bytes)
    }

    async fn submit(
        &mut self,
        submission: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, std::io::Error> {
        self.submits += 1;
        if self.refuses {
            return Err(std::io::Error::other(REFUSAL));
        }
        let Ok(receipt) = self.pool.submit(submission).await;
        Ok(receipt)
    }

    async fn submissions(
        &self,
    ) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, std::io::Error> {
        let Ok(submissions) = self.pool.submissions().await;
        Ok(submissions)
    }

    async fn withdraw(
        &mut self,
        receipt: &Receipt<MemorySubmissionId>,
    ) -> Result<(), std::io::Error> {
        let Ok(()) = self.pool.withdraw(receipt).await;
        Ok(())
    }

    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), std::io::Error> {
        let Ok(()) = self.pool.announce(announcement).await;
        Ok(())
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, std::io::Error> {
        let Ok(announcements) = self.pool.announcements().await;
        Ok(announcements)
    }
}

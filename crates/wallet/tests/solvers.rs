//! The solver announcements of the wallet (research D8), with the memory implementations: the four checks of each
//! announcement, the latest valid announcement of each identifier, and the sequence numbers of the solver side.

mod common;

use std::sync::Arc;

use alloy::primitives::{Address, B256};
use alloy::signers::SignerSync;
use alloy::signers::local::PrivateKeySigner;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, IntentPool, MemoryIntentPool, MinimumFee, SolverAnnouncement,
    SubmissionType,
};
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::IdentifierString;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::solvers::AnnouncementCheckError;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::submit::{KeyEventSubmitter, MemoryKeyEventSubmitter};
use anoma_wallet::testing::TestIdentity;
use anoma_wallet::{Error, Wallet};
use anyhow::Context;
use common::{DEPLOYMENT, HOME, RecordingProver};

#[tokio::test]
async fn check_announcement_accepts_an_announcement_of_the_current_key_event() -> anyhow::Result<()>
{
    let solver = AnnouncingSolver::new()?;
    let wallet = wallet(Vec::new()).await?;

    wallet
        .check_announcement(&solver.announcement(0, 1)?)
        .await?;

    rotate(&wallet, &solver).await?;
    wallet
        .check_announcement(&solver.announcement(1, 2)?)
        .await
        .context("an announcement of the key event after a rotation")?;
    Ok(())
}

#[tokio::test]
async fn check_announcement_gives_the_error_of_each_failed_check() -> anyhow::Result<()> {
    let solver = AnnouncingSolver::new()?;
    let wallet = wallet(Vec::new()).await?;
    let valid = solver.announcement(0, 1)?;
    wallet
        .check_announcement(&valid)
        .await
        .context("the unchanged announcement")?;

    let signed = |change: &dyn Fn(&mut SolverAnnouncement)| -> anyhow::Result<SolverAnnouncement> {
        let mut announcement = valid.clone();
        change(&mut announcement);
        solver.sign(&mut announcement, 0)?;
        Ok(announcement)
    };
    let mut other_gas_key = valid.clone();
    other_gas_key.submitter_signature = PrivateKeySigner::random()
        .sign_hash_sync(&valid.digest())?
        .as_bytes()
        .into();
    let mut changed_owner_signature = valid.clone();
    changed_owner_signature.owner_signature[0] ^= 0xff;
    let mut other_owner_key = valid.clone();
    solver.sign(&mut other_owner_key, 1)?;
    other_owner_key.submitter_signature = valid.submitter_signature;
    let no_inception = IdentifierString {
        inception: None,
        ..solver.identifier_string()?
    };
    let cases = [
        (
            "another version",
            signed(&|announcement| announcement.version = ANNOUNCEMENT_VERSION + 1)?,
            AnnouncementCheckError::UnsupportedVersion(ANNOUNCEMENT_VERSION + 1),
        ),
        (
            "another settlement chain",
            signed(&|announcement| announcement.settlement_chain += 1)?,
            AnnouncementCheckError::WrongDeployment,
        ),
        (
            "another verifier",
            signed(&|announcement| announcement.verifier = Address::repeat_byte(0x77))?,
            AnnouncementCheckError::WrongDeployment,
        ),
        (
            "a submitter signature of another gas key",
            other_gas_key,
            AnnouncementCheckError::InvalidSubmitterSignature(valid.submitter),
        ),
        (
            "an identifier with no inception and no account",
            signed(&|announcement| announcement.identifier = no_inception.to_string())?,
            AnnouncementCheckError::NotResolvable(
                Error::NotResolvable {
                    identifier: no_inception.identifier,
                }
                .to_string(),
            ),
        ),
        (
            "other payload keys",
            signed(&|announcement| {
                announcement.payload_keys = GrumpkinSecretKeys::random().public_keys();
            })?,
            AnnouncementCheckError::PayloadKeysMismatch,
        ),
        (
            "a changed owner signature",
            changed_owner_signature,
            AnnouncementCheckError::InvalidOwnerSignature,
        ),
        (
            "an owner signature of another key event",
            other_owner_key,
            AnnouncementCheckError::InvalidOwnerSignature,
        ),
    ];
    for (name, announcement, expected) in cases {
        let result = wallet.check_announcement(&announcement).await;
        assert!(
            matches!(
                &result,
                Err(Error::InvalidAnnouncement { identifier, reason })
                    if *identifier == announcement.identifier && *reason == expected
            ),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn check_announcement_gives_stale_key_event_for_a_key_event_before_the_current_one()
-> anyhow::Result<()> {
    let solver = AnnouncingSolver::new()?;
    let wallet = wallet(Vec::new()).await?;
    let announcement = solver.announcement(0, 1)?;

    rotate(&wallet, &solver).await?;

    let result = wallet.check_announcement(&announcement).await;
    assert!(
        matches!(
            result,
            Err(Error::InvalidAnnouncement {
                reason: AnnouncementCheckError::StaleKeyEvent {
                    announced: 0,
                    current: 1
                },
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn solvers_gives_the_valid_announcement_with_the_highest_sequence_number_of_each_identifier()
-> anyhow::Result<()> {
    let [first, second] = [AnnouncingSolver::new()?, AnnouncingSolver::new()?];
    let mut forged = first.announcement(0, 9)?;
    forged.owner_signature[0] ^= 0xff;
    // A memory pool keeps the last announcement of each identifier, so each announcement of `first` has a pool.
    let mut pools = [pool(), pool(), pool()];
    for (pool, announcement) in [
        (0, first.announcement(0, 1)?),
        (1, first.announcement(0, 2)?),
        (2, forged),
        (0, second.announcement(0, 5)?),
        (1, second.announcement(0, 5)?),
    ] {
        pools[pool].announce(&announcement).await?;
    }
    let wallet = wallet(Vec::from(pools)).await?;

    let mut solvers = wallet.solvers().await?;

    solvers.sort_by_key(|announcement| announcement.sequence_number);
    assert_eq!(
        solvers,
        [first.announcement(0, 2)?, second.announcement(0, 5)?],
        "the forged announcement with a higher sequence number does not win, and a copy in two pools counts once"
    );
    Ok(())
}

#[tokio::test]
async fn solvers_leaves_out_an_identifier_whose_announcements_are_all_stale() -> anyhow::Result<()>
{
    let solver = AnnouncingSolver::new()?;
    let mut pool = pool();
    pool.announce(&solver.announcement(0, 1)?).await?;
    let wallet = wallet(vec![pool]).await?;
    assert_eq!(
        wallet.solvers().await?.len(),
        1,
        "the announcement is valid before the rotation"
    );

    rotate(&wallet, &solver).await?;

    assert_eq!(wallet.solvers().await?, []);
    Ok(())
}

#[tokio::test]
async fn next_announcement_sequence_number_grows_for_each_identity_apart() -> anyhow::Result<()> {
    let mut wallet = wallet(Vec::new()).await?;
    let phrase = RecoveryPhrase::generate();
    let first = wallet.create_identity(&phrase)?.index;
    let second = wallet.create_identity(&phrase)?.index;

    let numbers = [
        wallet.next_announcement_sequence_number(first)?,
        wallet.next_announcement_sequence_number(first)?,
        wallet.next_announcement_sequence_number(second)?,
        wallet.next_announcement_sequence_number(first)?,
    ];

    assert_eq!(numbers, [0, 1, 0, 2]);
    let unknown = second + 1;
    let result = wallet.next_announcement_sequence_number(unknown);
    assert!(
        matches!(result, Err(Error::UnknownIdentity { identity }) if identity == unknown),
        "{result:?}"
    );
    Ok(())
}

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// A new wallet on the memory chains of the tests, with the pools.
async fn wallet(pools: Vec<MemoryIntentPool>) -> anyhow::Result<TestWallet> {
    Ok(Wallet::create(
        MemoryStore::default(),
        common::parts_with_pools(Arc::new(RecordingProver::default()), pools),
    )
    .await?)
}

fn pool() -> MemoryIntentPool {
    MemoryIntentPool::new(common::POOL_LIFETIME)
}

/// Creates the account of the solver on the home chain of the wallet, with its key event 1.
async fn rotate(wallet: &TestWallet, solver: &AnnouncingSolver) -> anyhow::Result<()> {
    MemoryKeyEventSubmitter::new(HOME, &wallet.parts().key_states)
        .submit(
            &solver
                .identity
                .rotation(1, true)
                .map_err(anyhow::Error::from_boxed)?,
        )
        .await?;
    Ok(())
}

/// A solver identity of a new phrase and its gas key. It signs announcements for the deployment of the tests.
struct AnnouncingSolver {
    identity: TestIdentity,
    gas_key: PrivateKeySigner,
}

impl AnnouncingSolver {
    fn new() -> anyhow::Result<Self> {
        Ok(Self {
            identity: TestIdentity::new(&HOME).map_err(anyhow::Error::from_boxed)?,
            gas_key: PrivateKeySigner::random(),
        })
    }

    /// The identifier string with the inception, which resolves before the account exists.
    fn identifier_string(&self) -> anyhow::Result<IdentifierString> {
        Ok(IdentifierString {
            home_chain_id: HOME.chain_id,
            identifier: self.identity.identifier,
            inception: Some(
                self.identity
                    .key_event(0)
                    .map_err(anyhow::Error::from_boxed)?,
            ),
        })
    }

    /// The announcement of key event `key_event` with the sequence number, signed by the keys of that key event.
    fn announcement(
        &self,
        key_event: u64,
        sequence_number: u64,
    ) -> anyhow::Result<SolverAnnouncement> {
        let internal_identity = self
            .identity
            .internal_identity(key_event)
            .map_err(anyhow::Error::from_boxed)?;
        let mut announcement = SolverAnnouncement {
            version: ANNOUNCEMENT_VERSION,
            identifier: self.identifier_string()?.to_string(),
            key_event_sequence_number: key_event,
            payload_keys: internal_identity.grumpkin_secret_keys().public_keys(),
            settlement_chain: DEPLOYMENT.verifier.chain_id,
            verifier: Address::from(DEPLOYMENT.verifier.verifier),
            submitter: self.gas_key.address(),
            logic_refs: vec![common::token_logic_ref(), common::intent_logic_ref()],
            minimum_fees: vec![MinimumFee {
                submission_type: SubmissionType::Fee,
                logic_ref: common::token_logic_ref(),
                label_ref: common::token_logic_ref(),
                quantity: 10,
            }],
            sequence_number,
            created_at: 0,
            owner_signature: Default::default(),
            submitter_signature: Default::default(),
        };
        self.sign(&mut announcement, key_event)?;
        Ok(announcement)
    }

    /// Signs the digest of the announcement with the owner key of key event `key_event` and with the gas key.
    fn sign(&self, announcement: &mut SolverAnnouncement, key_event: u64) -> anyhow::Result<()> {
        let digest: B256 = announcement.digest();
        let owner_key = self
            .identity
            .internal_identity(key_event)
            .map_err(anyhow::Error::from_boxed)?;
        announcement.owner_signature =
            anoma_account::sign_hash(owner_key.owner_signing_key(), digest)?
                .as_ref()
                .try_into()?;
        announcement.submitter_signature = self.gas_key.sign_hash_sync(&digest)?.as_bytes().into();
        Ok(())
    }
}

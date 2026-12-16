//! The issuer identity and the mint (FR-018, FR-019, SC-006): an issuer identity comes from its own phrase, with the
//! owner key of role 5 and no next key, and each mint creates tokens of its one kind.

mod common;

use std::sync::Arc;
use std::time::Duration;

use alloy::primitives::{B256, Bytes};
use anoma_arm::Fr;
use anoma_arm::belt::Belt;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent::FeePayload;
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, PooledSubmission, Receipt,
    SolverAnnouncement, Submission,
};
use anoma_prover::action::ProvedAction;
use anoma_prover::circuit_prover::Target;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{IdentifierString, InternalIdentity, KeyEvent, SignedKeyEvent};
use anoma_wallet::issuer::{ISSUER_WARNING, NewIssuer};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::{
    IdentityKind, KeyEventRecord, KeyEventState, MemoryStore, ResourceOwner, ResourceState,
    StoreTx, TransactionKind, TransactionRecord, TransactionState, WalletStore,
};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use common::{HOME, RecordingProver};

type MemoryWallet<P = MemoryIntentPool> =
    Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, P>;

/// A wallet with a recording prover, the solver keys, and an owner of another wallet that receives the mints.
struct Setup {
    wallet: MemoryWallet,
    prover: Arc<RecordingProver>,
    chain: MemoryChainReader,
    solver: GrumpkinSecretKeys,
    /// The choice of `solver`.
    choice: SolverChoice,
    receiver: InternalIdentity,
    receiver_string: IdentifierString,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let prover = Arc::new(RecordingProver::default());
        let solver = GrumpkinSecretKeys::random();
        let parts = common::parts(prover.clone());
        let chain = parts.chain.clone();
        let receiver_phrase = RecoveryPhrase::generate();
        let receiver = receiver_phrase.internal_identity(0, 0)?;
        let inception = KeyEvent::new(
            0,
            &receiver.external_identity(),
            anoma_account::key_digest(
                receiver_phrase
                    .internal_identity(0, 1)?
                    .owner_signing_key()
                    .verifying_key(),
            ),
        );
        let receiver_string = IdentifierString {
            home_chain_id: HOME.chain_id,
            identifier: inception.identifier(&HOME),
            inception: Some(inception),
        };
        Ok(Self {
            wallet: Wallet::create(MemoryStore::default(), parts).await?,
            prover,
            chain,
            choice: SolverChoice::keys(solver.public_keys()),
            solver,
            receiver,
            receiver_string,
        })
    }

    /// The kind of the tokens of the issuer identity of `phrase`.
    fn kind(phrase: &RecoveryPhrase) -> anyhow::Result<TokenKind> {
        Ok(TokenKind {
            logic_ref: common::token_logic_ref(),
            label_ref: phrase
                .issuer_identity(0)?
                .external_identity()
                .owner_key_hash(),
        })
    }

    fn transactions(&self) -> anyhow::Result<Vec<TransactionRecord>> {
        let mut store = self.wallet.store().clone();
        Ok(store.transaction(|tx| tx.transactions())?)
    }

    async fn pooled(&self) -> anyhow::Result<Vec<(MemorySubmissionId, Submission)>> {
        Ok(self.wallet.parts().pools[0]
            .submissions()
            .await?
            .into_iter()
            .map(|pooled| (pooled.id, pooled.submission))
            .collect())
    }

    /// The tokens of the actions that the receiver finds, in the order of the actions.
    fn received(&self, actions: &[ProvedAction]) -> Vec<Resource> {
        let keys = self.receiver.grumpkin_secret_keys();
        actions
            .iter()
            .flat_map(|proved| &proved.action.resources)
            .filter(|instance| !instance.is_consumed)
            .filter_map(|instance| GrumpkinDiscovery.discover(&instance.app_data, &keys))
            .flatten()
            .filter_map(|fields| Resource::from_fields(fields.as_slice().try_into().ok()?).ok())
            .collect()
    }
}

/// The key events of identity `identity` in the store of the wallet.
fn key_events(wallet: &MemoryWallet, identity: u32) -> anyhow::Result<Vec<KeyEventRecord>> {
    let mut store = wallet.store().clone();
    Ok(store.transaction(|tx| tx.key_events(identity))?)
}

#[tokio::test]
async fn create_issuer_takes_the_owner_key_of_role_5_at_index_0() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let issuer = setup.wallet.create_issuer(&phrase)?;

    let inception = issuer
        .identifier_string
        .inception
        .clone()
        .ok_or_else(|| anyhow::anyhow!("the identifier string has the inception"))?;
    let keys = phrase.issuer_identity(0)?;
    assert_eq!(
        inception.external_identity,
        keys.external_identity().to_contract(),
        "the keys of issuer identity 0 of the phrase, with the owner key of role 5 at index 0"
    );
    assert_ne!(
        inception.external_identity.ownerKey,
        phrase
            .internal_identity(0, 0)?
            .external_identity()
            .to_contract()
            .ownerKey,
        "the owner key is not the one of role 0"
    );

    let mut store = setup.wallet.store().clone();
    let key_events = store.transaction(|tx| tx.key_events(issuer.index))?;
    let [key_event] = key_events.as_slice() else {
        anyhow::bail!("the issuer identity has one key event: {key_events:?}")
    };
    assert_eq!(key_event.internal_identity, keys);
    assert_eq!(key_event.derivation_secret, phrase.derivation_secret(0, 0)?);
    assert_eq!(key_event.key_event, inception);
    assert_eq!(
        key_event.signature.len(),
        0,
        "the inception needs no signature"
    );
    assert_eq!(key_event.state, KeyEventState::Signed);
    Ok(())
}

#[tokio::test]
async fn create_issuer_commits_to_no_next_key() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let NewIssuer {
        index,
        identifier_string,
        ..
    } = setup.wallet.create_issuer(&RecoveryPhrase::generate())?;

    let inception = identifier_string
        .inception
        .clone()
        .ok_or_else(|| anyhow::anyhow!("the identifier string has the inception"))?;
    assert_eq!(inception.sequence_number, 0);
    assert_eq!(inception.next_key_digest, B256::ZERO);
    assert_eq!(identifier_string.home_chain_id, HOME.chain_id);
    assert_eq!(identifier_string.identifier, inception.identifier(&HOME));

    let record = setup.wallet.identity(index)?;
    assert_eq!(record.kind, IdentityKind::Issuer);
    assert_eq!(record.identifier, identifier_string.identifier);
    assert_eq!(record.inception, inception);
    assert_eq!(record.sequence_number, 0);
    assert!(!record.has_code);
    assert_eq!(
        setup.wallet.identifier_string(index).await?,
        identifier_string,
        "the identifier string keeps the inception while the account has no code"
    );
    Ok(())
}

#[tokio::test]
async fn create_issuer_returns_the_warning_of_fr_019() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let issuer = setup.wallet.create_issuer(&RecoveryPhrase::generate())?;
    assert_eq!(issuer.warning, ISSUER_WARNING);
    for words in ["steals the issuer key", "no limit", "no rotation"] {
        assert!(
            ISSUER_WARNING.contains(words),
            "the warning says {words:?}: {ISSUER_WARNING}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn rotate_of_an_issuer_identity_gives_issuer_cannot_rotate_before_any_write()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let issuer = setup.wallet.create_issuer(&phrase)?;
    let key_events = |wallet: &MemoryWallet| -> anyhow::Result<_> {
        let mut store = wallet.store().clone();
        Ok(store.transaction(|tx| tx.key_events(issuer.index))?)
    };
    let before = (key_events(&setup.wallet)?, setup.wallet.identities()?);

    let result = setup
        .wallet
        .rotate(issuer.index, &phrase, RotationReason::Theft);

    assert!(
        matches!(result, Err(Error::IssuerCannotRotate { identity }) if identity == issuer.index),
        "{result:?}"
    );
    assert_eq!(
        (key_events(&setup.wallet)?, setup.wallet.identities()?),
        before,
        "the wallet keeps nothing"
    );
    Ok(())
}

#[tokio::test]
async fn restore_with_the_kind_issuer_keeps_the_issuer_identity_that_create_issuer_keeps()
-> anyhow::Result<()> {
    let phrase = RecoveryPhrase::generate();
    let mut earlier = Setup::new().await?;
    earlier.wallet.create_issuer(&phrase)?;
    let mut setup = Setup::new().await?;

    let report = setup.wallet.restore(&phrase, IdentityKind::Issuer).await?;

    assert_eq!(
        report.identities,
        earlier.wallet.identities()?,
        "issuer identity 0 of the phrase, although it has no account and no resource"
    );
    assert_eq!(report.resources, []);
    assert_eq!(
        key_events(&setup.wallet, 0)?,
        key_events(&earlier.wallet, 0)?,
        "the inception with the owner key of role 5 and a zero next key digest, and its keys"
    );
    let receiver_string = setup.receiver_string.clone();
    let sent = setup
        .wallet
        .mint(0, &receiver_string, 7, 2, &setup.choice)
        .await?;
    assert_eq!(
        sent.kind,
        Setup::kind(&phrase)?,
        "the restored issuer identity mints tokens of the kind of its phrase"
    );
    Ok(())
}

#[tokio::test]
async fn restore_with_the_kind_issuer_finds_the_account_and_the_tokens_of_the_issuer_identity()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let keys = phrase.issuer_identity(0)?.external_identity();
    let inception = KeyEvent::new(0, &keys, B256::ZERO);
    let identifier = inception.identifier(&HOME);
    setup.wallet.parts().key_states.push(SignedKeyEvent {
        home_chain_id: HOME.chain_id,
        identifier,
        inception: None,
        key_event: inception.clone(),
        signature: Bytes::new(),
    });
    // A token of another kind that another party sent to the issuer identity.
    let token = Resource {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(5u64),
        value_ref: keys.owner_key_hash(),
        quantity: 3,
        nonce: Fr::from(1u64),
        nullifier_key_commitment: keys.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::from(2u64),
    };
    common::receive(&setup.chain, &token, &keys.grumpkin_public_keys())?;

    let report = setup.wallet.restore(&phrase, IdentityKind::Issuer).await?;

    let [identity] = report.identities.as_slice() else {
        anyhow::bail!("an issuer phrase restores one identity: {report:?}")
    };
    assert_eq!(
        (
            identity.index,
            identity.kind,
            identity.identifier,
            identity.sequence_number,
            identity.has_code
        ),
        (0, IdentityKind::Issuer, identifier, 0, true)
    );
    let key_events = key_events(&setup.wallet, 0)?;
    let [key_event] = key_events.as_slice() else {
        anyhow::bail!("the issuer identity has only its inception: {key_events:?}")
    };
    assert_eq!(
        (&key_event.key_event, key_event.state),
        (&inception, KeyEventState::OnChain)
    );
    let [resource] = report.resources.as_slice() else {
        anyhow::bail!("the restore finds the token of the issuer identity: {report:?}")
    };
    assert_eq!(
        (&resource.resource, resource.owner, resource.state),
        (
            &token,
            ResourceOwner {
                identity: 0,
                sequence_number: 0,
                unpublished: None
            },
            ResourceState::Unspent
        )
    );
    Ok(())
}

#[tokio::test]
async fn an_owner_phrase_never_gives_the_issuer_key() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let issuer_key = phrase
        .issuer_identity(0)?
        .external_identity()
        .to_contract()
        .ownerKey;
    for _ in 0..3 {
        setup.wallet.create_identity(&phrase)?;
    }
    for record in setup.wallet.identities()? {
        assert_ne!(record.inception.external_identity.ownerKey, issuer_key);
        for sequence_number in 0..4 {
            let owner = phrase.internal_identity(record.index, sequence_number)?;
            assert_ne!(
                owner.external_identity().to_contract().ownerKey,
                issuer_key,
                "the owner key of key event {sequence_number} of identity {}",
                record.index
            );
        }
    }
    let issuer = setup.wallet.create_issuer(&phrase);
    assert!(
        matches!(issuer, Err(Error::PhraseInUse { identity: 0 })),
        "the phrase of the owner identities gives no issuer identity: {issuer:?}"
    );
    assert_eq!(
        setup.wallet.identities()?.len(),
        3,
        "the wallet keeps nothing"
    );
    Ok(())
}

#[tokio::test]
async fn create_issuer_with_the_phrase_of_an_issuer_identity_gives_phrase_in_use()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let first = setup.wallet.create_issuer(&phrase)?;
    let second = setup.wallet.create_issuer(&phrase);
    assert!(
        matches!(second, Err(Error::PhraseInUse { identity }) if identity == first.index),
        "{second:?}"
    );
    assert_eq!(setup.wallet.identities()?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn create_issuer_takes_the_next_free_index_and_keeps_the_owner_identities()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner_phrase = RecoveryPhrase::generate();
    let issuer_phrase = RecoveryPhrase::generate();
    setup.wallet.create_identity(&owner_phrase)?;
    let issuer = setup.wallet.create_issuer(&issuer_phrase)?;
    assert_eq!(issuer.index, 1);
    assert_eq!(
        issuer
            .identifier_string
            .inception
            .map(|inception| inception.external_identity),
        Some(
            issuer_phrase
                .issuer_identity(0)?
                .external_identity()
                .to_contract()
        ),
        "the issuer identity is identity 0 of its own phrase"
    );
    let owner = setup.wallet.create_identity(&owner_phrase)?;
    assert_eq!(owner.index, 2);
    assert_eq!(
        setup
            .wallet
            .identities()?
            .iter()
            .map(|record| (record.index, record.kind))
            .collect::<Vec<_>>(),
        [
            (0, IdentityKind::Owner),
            (1, IdentityKind::Issuer),
            (2, IdentityKind::Owner)
        ]
    );
    Ok(())
}

#[tokio::test]
async fn mint_pools_a_partial_transaction_that_creates_the_tokens_for_the_receiver()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let issuer = setup.wallet.create_issuer(&phrase)?;
    let kind = Setup::kind(&phrase)?;
    let receiver_string = setup.receiver_string.clone();
    let sent = setup
        .wallet
        .mint(issuer.index, &receiver_string, 7, 2, &setup.choice)
        .await?;
    assert_eq!(sent.kind, kind);

    let pooled = setup.pooled().await?;
    let [(_, submission)] = pooled.as_slice() else {
        anyhow::bail!("the pool holds one submission: {pooled:?}")
    };
    assert_eq!(submission.blob_hash(), sent.submission.blob_hash);
    let actions = submission.actions.as_slice();
    let [action] = actions else {
        anyhow::bail!("the mint is one action")
    };
    let [consumed, created] = action.action.resources.as_slice() else {
        anyhow::bail!("the mint consumes one resource and creates one")
    };
    assert!(consumed.is_consumed && !created.is_consumed);
    assert_eq!(created.tag, sent.created);

    let [token] = setup
        .received(actions)
        .try_into()
        .map_err(|received| anyhow::anyhow!("the receiver finds one token: {received:?}"))?;
    let receiver = setup.receiver.external_identity();
    assert_eq!(
        (token.logic_ref, token.label_ref),
        (kind.logic_ref, kind.label_ref)
    );
    assert_eq!(token.value_ref, receiver.owner_key_hash());
    assert_eq!(
        token.nullifier_key_commitment,
        receiver.nullifier_key_commitment
    );
    assert_eq!(token.quantity, 7);
    assert!(!token.is_ephemeral);

    let fee_plaintexts = GrumpkinDiscovery
        .discover(&created.app_data, &setup.solver)
        .ok_or_else(|| anyhow::anyhow!("the solver finds the fee payload"))?;
    let [fee_plaintext] = fee_plaintexts.as_slice() else {
        anyhow::bail!("the solver finds only the fee payload")
    };
    let fee = FeePayload::from_fields(fee_plaintext)?;
    assert_eq!(
        (fee.logic_ref, fee.label_ref, fee.quantity),
        (kind.logic_ref, kind.label_ref, 2),
        "the fee is in the kind of the issuer"
    );
    assert!(
        fee.check(actions).is_ok(),
        "the delta is the fee plus the rcv sum"
    );

    assert_eq!(
        setup.prover.proofs(),
        [
            ("compliance_2".to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
        ],
        "the device makes only the leaf proofs"
    );
    assert_eq!(
        setup.transactions()?,
        [TransactionRecord {
            id: sent.transaction,
            kind: TransactionKind::Mint,
            consumed: Vec::new(),
            created: vec![sent.created],
            fee_kind: kind,
            fee_quantity: 2,
            sent_at_block: 0,
            expires_at: sent.submission.expires_at,
            state: TransactionState::InPool,
        }]
    );
    Ok(())
}

#[tokio::test]
async fn mint_at_two_times_gives_tokens_of_one_kind() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let phrase = RecoveryPhrase::generate();
    let issuer = setup.wallet.create_issuer(&phrase)?;
    let receiver_string = setup.receiver_string.clone();
    let first = setup
        .wallet
        .mint(issuer.index, &receiver_string, 3, 1, &setup.choice)
        .await?;
    let first_actions = setup.pooled().await?[0].1.actions.clone();
    common::execute(
        &setup.chain,
        &first_actions
            .iter()
            .map(|proved| proved.action.clone())
            .collect::<Vec<_>>(),
    );
    assert_eq!(setup.wallet.scan().await?.settled, [first.transaction]);

    let second = setup
        .wallet
        .mint(issuer.index, &receiver_string, 5, 1, &setup.choice)
        .await?;
    let kind = setup.wallet.token_kind(&issuer.identifier_string).await?;
    assert_eq!((first.kind, second.kind), (kind, kind));
    let pooled = setup.pooled().await?;
    let tokens: Vec<_> = pooled
        .iter()
        .flat_map(|(_, submission)| setup.received(&submission.actions))
        .map(|token| {
            (
                TokenKind {
                    logic_ref: token.logic_ref,
                    label_ref: token.label_ref,
                },
                token.quantity,
            )
        })
        .collect();
    assert_eq!(tokens, [(kind, 3), (kind, 5)]);
    Ok(())
}

#[tokio::test]
async fn mint_shows_the_root_of_the_commitments_that_the_wallet_holds() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let issuer = setup.wallet.create_issuer(&RecoveryPhrase::generate())?;
    let receiver_string = setup.receiver_string.clone();
    setup
        .wallet
        .mint(issuer.index, &receiver_string, 1, 0, &setup.choice)
        .await?;

    let other = Resource {
        quantity: 4,
        nullifier_key_commitment: NullifierKey(Fr::from(9u64)).commitment(),
        rand_seed: Fr::from(10u64),
        ..Resource::default()
    };
    common::receive(
        &setup.chain,
        &other,
        &GrumpkinSecretKeys::random().public_keys(),
    )?;
    setup.wallet.scan().await?;
    setup
        .wallet
        .mint(issuer.index, &receiver_string, 1, 0, &setup.choice)
        .await?;

    let mut belt = Belt::default();
    let empty = belt.root();
    belt.append(&[other.commitment()])?;
    let roots: Vec<Fr> = setup
        .pooled()
        .await?
        .iter()
        .flat_map(|(_, submission)| &submission.actions)
        .flat_map(|proved| &proved.action.resources)
        .filter(|instance| instance.is_consumed)
        .map(|instance| instance.commitment_tree_root)
        .collect();
    assert_eq!(
        roots,
        [empty, belt.root()],
        "the ephemeral token shows a recent historical root"
    );
    Ok(())
}

#[tokio::test]
async fn mint_of_an_owner_identity_gives_not_issuer() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.create_identity(&RecoveryPhrase::generate())?;
    let receiver_string = setup.receiver_string.clone();
    let sent = setup
        .wallet
        .mint(0, &receiver_string, 1, 0, &setup.choice)
        .await;
    assert!(
        matches!(sent, Err(Error::NotIssuer { identity: 0 })),
        "{sent:?}"
    );
    assert_eq!(setup.prover.proofs(), [], "the wallet proves nothing");
    assert_eq!(setup.pooled().await?, [], "the wallet sends nothing");
    assert_eq!(setup.transactions()?, []);
    Ok(())
}

#[tokio::test]
async fn mint_of_an_unknown_identity_gives_unknown_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let receiver_string = setup.receiver_string.clone();
    let sent = setup
        .wallet
        .mint(3, &receiver_string, 1, 0, &setup.choice)
        .await;
    assert!(
        matches!(sent, Err(Error::UnknownIdentity { identity: 3 })),
        "{sent:?}"
    );
    Ok(())
}

#[tokio::test]
async fn mint_whose_quantity_and_fee_need_more_than_128_bits_gives_mint_overflow()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let issuer = setup.wallet.create_issuer(&RecoveryPhrase::generate())?;
    let receiver_string = setup.receiver_string.clone();
    let sent = setup
        .wallet
        .mint(issuer.index, &receiver_string, u128::MAX, 1, &setup.choice)
        .await;
    assert!(
        matches!(
            sent,
            Err(Error::MintOverflow {
                quantity: u128::MAX,
                fee: 1
            })
        ),
        "{sent:?}"
    );
    assert_eq!(setup.pooled().await?, []);
    Ok(())
}

#[tokio::test]
async fn mint_to_an_identifier_string_of_another_home_chain_gives_wrong_home_chain()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let issuer = setup.wallet.create_issuer(&RecoveryPhrase::generate())?;
    let other_chain = IdentifierString {
        home_chain_id: 1,
        ..setup.receiver_string.clone()
    };
    let sent = setup
        .wallet
        .mint(issuer.index, &other_chain, 1, 0, &setup.choice)
        .await;
    assert!(
        matches!(
            sent,
            Err(Error::WrongHomeChain {
                expected: 31_337,
                found: 1
            })
        ),
        "{sent:?}"
    );
    assert_eq!(setup.prover.proofs(), []);
    assert_eq!(setup.transactions()?, []);
    Ok(())
}

#[tokio::test]
async fn mint_that_the_pool_refuses_gives_pool_and_a_failed_transaction() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let mut wallet: MemoryWallet<FailingPool> = Wallet::create(
        MemoryStore::default(),
        common::parts_with_pools(Arc::new(RecordingProver::default()), vec![FailingPool]),
    )
    .await?;
    let issuer = wallet.create_issuer(&RecoveryPhrase::generate())?;
    let sent = wallet
        .mint(issuer.index, &setup.receiver_string, 1, 0, &setup.choice)
        .await;
    assert!(matches!(sent, Err(Error::Pool(_))), "{sent:?}");
    let transactions = wallet.store().clone().transaction(|tx| tx.transactions())?;
    assert_eq!(
        transactions
            .iter()
            .map(|record| (record.kind, record.state))
            .collect::<Vec<_>>(),
        [(TransactionKind::Mint, TransactionState::Failed)]
    );
    Ok(())
}

/// A pool whose relay does not answer.
struct FailingPool;

impl IntentPool for FailingPool {
    type SubmissionId = MemorySubmissionId;
    type Error = std::io::Error;

    fn lifetime(&self) -> Duration {
        common::POOL_LIFETIME
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        MemoryIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        MemoryIntentPool::id_from_bytes(bytes)
    }

    async fn submit(
        &mut self,
        _: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, std::io::Error> {
        Err(std::io::Error::other("the relay does not answer"))
    }

    async fn submissions(
        &self,
    ) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, std::io::Error> {
        Ok(Vec::new())
    }

    async fn withdraw(&mut self, _: &Receipt<MemorySubmissionId>) -> Result<(), std::io::Error> {
        Ok(())
    }

    async fn announce(&mut self, _: &SolverAnnouncement) -> Result<(), std::io::Error> {
        Ok(())
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, std::io::Error> {
        Ok(Vec::new())
    }
}

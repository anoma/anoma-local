//! The P256Account on anvil checks a rotation and a user operation signature that Rust signs with a P-256 key, and the
//! factory gives the address that Rust computes offline, so the messages, the signatures and the addresses are the same
//! in both languages. Behind `slow-tests`: it needs anvil.

#![cfg(feature = "slow-tests")]

use alloy::node_bindings::{Anvil, AnvilInstance};
use alloy::primitives::{Address, B256, U256, keccak256, uint};
use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::signers::local::PrivateKeySigner;
use anoma_account::{
    account_address, factory_external_identity, key_digest, public_key, sign_hash, sign_rotation,
};
use anoma_bindings::generated::p256_account::IP256Account::{ExternalIdentity, GrumpkinPoint};
use anoma_bindings::generated::p256_account::P256Account::{
    self, P256AccountInstance, PackedUserOperation,
};
use anoma_bindings::generated::p256_account_factory::P256AccountFactory::{
    self, P256AccountFactoryInstance,
};
use anyhow::{Context, ensure};
use p256::ecdsa::SigningKey;

/// The `validationData` of a user operation that the key signed.
const SIG_VALIDATION_SUCCESS: U256 = U256::ZERO;

/// The `validationData` of a user operation that the key did not sign.
const SIG_VALIDATION_FAILED: U256 = U256::ONE;

/// The modulus of the BN254 scalar field.
const FIELD_MODULUS: U256 =
    uint!(21888242871839275222246405745257275088548364400416034343698204186575808495617_U256);

/// The y coordinate of the Grumpkin generator `(1, y)`.
const GRUMPKIN_GENERATOR_Y: U256 = uint!(0x2cf135e7506a45d632d270d45f1181294833fc48d823f272c_U256);

#[tokio::test]
async fn rotate_accepts_a_rotation_that_rust_signs() -> anyhow::Result<()> {
    let key = signing_key("key")?;
    let next_key = signing_key("next key")?;
    let new_next_key = signing_key("new next key")?;
    let (_anvil, account) = deploy_account(&key, &next_key).await?;

    let new_identity = external_identity(&next_key, "next nullifier key");
    let new_next_key_digest = key_digest(new_next_key.verifying_key());
    let signature = sign_rotation(
        &next_key,
        *account.address(),
        U256::ONE,
        &new_identity,
        new_next_key_digest,
    )?;
    let receipt = account
        .rotate(new_identity.clone(), new_next_key_digest, signature)
        .send()
        .await
        .context("send the rotation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the rotation reverted");

    let key_state = account.getKeyState().call().await?;
    ensure!(
        key_state.externalIdentity == new_identity,
        "the external identity is not the new external identity"
    );
    ensure!(
        key_state.nextKeyDigest == new_next_key_digest,
        "the next-key digest is not the digest of the new next key"
    );
    ensure!(
        key_state.sequenceNumber == U256::ONE,
        "the sequence number is not 1"
    );
    Ok(())
}

#[tokio::test]
async fn account_address_is_the_address_of_get_address() -> anyhow::Result<()> {
    let (_anvil, provider) = spawn_anvil()?;
    let factory = P256AccountFactory::deploy(provider)
        .await
        .context("deploy the factory")?;
    let implementation = factory.IMPLEMENTATION().call().await?;
    let next_key_digest = key_digest(signing_key("next key")?.verifying_key());
    for seed in ["key", "another key"] {
        let inception = external_identity(&signing_key(seed)?, "nullifier key");
        let offline = account_address(
            *factory.address(),
            implementation,
            &inception,
            next_key_digest,
        );
        let address = get_address(&factory, &inception, next_key_digest).await?;
        ensure!(offline == address, "{seed}: {offline} is not {address}");
    }
    Ok(())
}

#[tokio::test]
async fn validate_user_op_accepts_a_user_operation_hash_that_rust_signs() -> anyhow::Result<()> {
    let key = signing_key("key")?;
    let next_key = signing_key("next key")?;
    let (_anvil, account) = deploy_account(&key, &next_key).await?;
    let user_op_hash = keccak256("user operation");

    let by_the_key = validate_user_op(&account, user_op_hash, &key).await?;
    ensure!(
        by_the_key == SIG_VALIDATION_SUCCESS,
        "the signature of the key is invalid"
    );
    let by_the_next_key = validate_user_op(&account, user_op_hash, &next_key).await?;
    ensure!(
        by_the_next_key == SIG_VALIDATION_FAILED,
        "the signature of the next key is valid"
    );
    Ok(())
}

/// Spawns anvil, deploys the factory and creates the account of `key` with the digest of `next_key`.
async fn deploy_account(
    key: &SigningKey,
    next_key: &SigningKey,
) -> anyhow::Result<(AnvilInstance, P256AccountInstance<DynProvider>)> {
    let (anvil, provider) = spawn_anvil()?;
    let factory = P256AccountFactory::deploy(provider.clone())
        .await
        .context("deploy the factory")?;
    let inception = external_identity(key, "nullifier key");
    let next_key_digest = key_digest(next_key.verifying_key());
    let address = get_address(&factory, &inception, next_key_digest).await?;
    let receipt = factory
        .createAccount(factory_external_identity(&inception), next_key_digest)
        .send()
        .await
        .context("send the account creation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the account creation reverted");
    Ok((anvil, P256Account::new(address, provider)))
}

/// Spawns anvil with the P-256 precompile and a provider that signs with its first key.
fn spawn_anvil() -> anyhow::Result<(AnvilInstance, DynProvider)> {
    let anvil = Anvil::new()
        .args(["--hardfork", "osaka"])
        .try_spawn()
        .context("spawn anvil")?;
    let signer: PrivateKeySigner = anvil.keys()[0].clone().into();
    let provider = ProviderBuilder::new()
        .wallet(signer)
        .connect_http(anvil.endpoint_url())
        .erased();
    Ok((anvil, provider))
}

/// The address that the factory gives for an inception.
async fn get_address(
    factory: &P256AccountFactoryInstance<DynProvider>,
    inception: &ExternalIdentity,
    next_key_digest: B256,
) -> anyhow::Result<Address> {
    factory
        .getAddress(factory_external_identity(inception), next_key_digest)
        .call()
        .await
        .context("call getAddress")
}

/// An external identity with the owner key `key`, the nullifier key commitment of a seed in the BN254 scalar field,
/// the Grumpkin generator as the discovery key and its negation as the encryption key.
fn external_identity(key: &SigningKey, nullifier_seed: &str) -> ExternalIdentity {
    ExternalIdentity {
        ownerKey: public_key(key.verifying_key()),
        nullifierKeyCommitment: (U256::from_be_bytes(keccak256(nullifier_seed).0) % FIELD_MODULUS)
            .into(),
        discoveryKey: GrumpkinPoint {
            x: U256::ONE,
            y: GRUMPKIN_GENERATOR_Y,
        },
        encryptionKey: GrumpkinPoint {
            x: U256::ONE,
            y: FIELD_MODULUS - GRUMPKIN_GENERATOR_Y,
        },
    }
}

/// Calls `validateUserOp` from the EntryPoint with the signature of `signer` over `user_op_hash`.
async fn validate_user_op(
    account: &P256AccountInstance<DynProvider>,
    user_op_hash: B256,
    signer: &SigningKey,
) -> anyhow::Result<U256> {
    let entry_point = account.entryPoint().call().await?;
    let user_op = PackedUserOperation {
        sender: *account.address(),
        signature: sign_hash(signer, user_op_hash)?,
        ..Default::default()
    };
    account
        .validateUserOp(user_op, user_op_hash, U256::ZERO)
        .from(entry_point)
        .call()
        .await
        .context("call validateUserOp from the EntryPoint")
}

/// A P-256 key whose secret scalar is the Keccak-256 hash of a seed.
fn signing_key(seed: &str) -> anyhow::Result<SigningKey> {
    SigningKey::from_slice(keccak256(seed).as_slice())
        .with_context(|| format!("derive a key from the seed {seed:?}"))
}

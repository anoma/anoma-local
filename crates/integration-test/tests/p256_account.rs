//! The P256Account on anvil checks a rotation and a user operation signature that Rust signs with a P-256 key, so the
//! messages and the signatures are the same in both languages. Behind `slow-tests`: it needs anvil.

#![cfg(feature = "slow-tests")]

use alloy::node_bindings::{Anvil, AnvilInstance};
use alloy::primitives::{Address, B256, U256, keccak256};
use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::signers::local::PrivateKeySigner;
use anoma_account::{key_digest, public_key, sign_hash, sign_rotation};
use anoma_bindings::generated::p256_account::P256Account::{
    self, P256AccountInstance, PackedUserOperation,
};
use anoma_bindings::generated::p256_account_factory::{IP256Account, P256AccountFactory};
use anyhow::{Context, ensure};
use p256::ecdsa::SigningKey;

/// The `validationData` of a user operation that the key signed.
const SIG_VALIDATION_SUCCESS: U256 = U256::ZERO;

/// The `validationData` of a user operation that the key did not sign.
const SIG_VALIDATION_FAILED: U256 = U256::ONE;

#[tokio::test]
async fn rotate_accepts_a_rotation_that_rust_signs() -> anyhow::Result<()> {
    let key = signing_key("key")?;
    let next_key = signing_key("next key")?;
    let new_next_key = signing_key("new next key")?;
    let (_anvil, account) = deploy_account(&key, &next_key).await?;

    let signature = sign_rotation(
        &next_key,
        *account.address(),
        U256::ONE,
        key_digest(new_next_key.verifying_key()),
    )?;
    let receipt = account
        .rotate(
            public_key(next_key.verifying_key()),
            key_digest(new_next_key.verifying_key()),
            signature,
        )
        .send()
        .await
        .context("send the rotation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the rotation reverted");

    let key_state = account.getKeyState().call().await?;
    ensure!(
        key_state.key == public_key(next_key.verifying_key()),
        "the key is not the next key"
    );
    ensure!(
        key_state.nextKeyDigest == key_digest(new_next_key.verifying_key()),
        "the next-key digest is not the digest of the new next key"
    );
    ensure!(
        key_state.sequenceNumber == U256::ONE,
        "the sequence number is not 1"
    );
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
    let anvil = Anvil::new()
        .args(["--hardfork", "osaka"])
        .try_spawn()
        .context("spawn anvil")?;
    let signer: PrivateKeySigner = anvil.keys()[0].clone().into();
    let provider = ProviderBuilder::new()
        .wallet(signer)
        .connect_http(anvil.endpoint_url())
        .erased();

    let factory = P256AccountFactory::deploy(provider.clone())
        .await
        .context("deploy the factory")?;
    // The factory bindings have their own type of the key.
    let first_key = public_key(key.verifying_key());
    let first_key = IP256Account::PublicKey {
        x: first_key.x,
        y: first_key.y,
    };
    let next_key_digest = key_digest(next_key.verifying_key());
    let address: Address = factory
        .getAddress(first_key.clone(), next_key_digest)
        .call()
        .await?;
    let receipt = factory
        .createAccount(first_key, next_key_digest)
        .send()
        .await
        .context("send the account creation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the account creation reverted");
    Ok((anvil, P256Account::new(address, provider)))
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

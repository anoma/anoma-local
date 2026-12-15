//! The solver announcements of the wallet (research D8), with the memory implementations.

mod common;

use std::sync::Arc;

use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{Error, Wallet};
use common::RecordingProver;

#[tokio::test]
async fn next_announcement_sequence_number_grows_for_each_identity_apart() -> anyhow::Result<()> {
    let mut wallet = Wallet::create(
        MemoryStore::default(),
        common::parts(Arc::new(RecordingProver::default())),
    )
    .await?;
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

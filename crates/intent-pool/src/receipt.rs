//! What a pool gives the creator of a submission: the id, the expiry and the secret to withdraw it.

use std::fmt;

use zeroize::Zeroize;

/// What a pool gives the creator when it takes a submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt<Id> {
    /// The locator of the pool. For the Nostr pool: its relays, separated by commas, then `@` and its Blossom server.
    pub pool: String,
    pub id: Id,
    /// The end of the pool lifetime of the submission, in Unix seconds.
    pub expires_at: u64,
    pub withdrawal_token: WithdrawalToken,
}

/// The secret with which the creator withdraws a submission. `Debug` redacts it, and it zeroizes on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct WithdrawalToken([u8; 32]);

impl WithdrawalToken {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for WithdrawalToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WithdrawalToken(redacted)")
    }
}

impl Drop for WithdrawalToken {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

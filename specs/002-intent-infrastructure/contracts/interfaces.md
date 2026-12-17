# Contract: Interfaces

**Decisions**: D2, D6, D8 in [research.md](../research.md)

Callers use each part below only through its trait (constitution VI). Each implementation passes the same contract tests: the tests take the trait as a generic parameter, are in the crate of the trait behind its `testing` feature (001 D15), and run once for each implementation.

The solver service also uses `ChainReader` and `WalletStore` of [001 contracts/interfaces.md](../../001-identity-and-keys/contracts/interfaces.md), and `CircuitProver` and `RootProofWrapper` of `anoma-prover`, as they are.

## IntentPool

Holds submissions and solver announcements for a time. It checks no proof, no payload and no signature: the solver and the wallet check what they read.

```rust
pub trait IntentPool {
    type SubmissionId: Clone + Ord + Debug + Send;
    type Error: std::error::Error + Send + Sync + 'static;

    /// How long the pool keeps a submission or an announcement.
    fn lifetime(&self) -> Duration;

    /// Puts a submission in the pool. The receipt holds the withdrawal token, a secret of the creator.
    async fn submit(&mut self, submission: &Submission) -> Result<Receipt<Self::SubmissionId>, Self::Error>;

    /// The live submissions: not expired, not withdrawn, and with a blob that decodes, oldest first.
    async fn submissions(&self) -> Result<Vec<PooledSubmission<Self::SubmissionId>>, Self::Error>;

    /// Asks the pool to drop the submission of the receipt. A solver that has it can still fill it.
    async fn withdraw(&mut self, receipt: &Receipt<Self::SubmissionId>) -> Result<(), Self::Error>;

    /// Puts an announcement in the pool, in place of the earlier ones of the same identifier where the transport can.
    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), Self::Error>;

    /// The live announcements as the pool has them, with no check of their signatures.
    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, Self::Error>;
}
```

- Implementations: `MemoryIntentPool` (`crates/intent-pool`), for tests and for a solver that gets its submissions directly; `NostrIntentPool` (`crates/nostr-intent-pool`), on relays and one Blossom server ([formats.md](formats.md), Nostr events).
- Guarantees:
  - `submit` gives a receipt whose `expires_at` is the time of the call plus `lifetime()`.
  - `submissions` gives each live submission once, with the blob that `submit` took, and no submission after its `expires_at` or after its withdrawal.
  - `withdraw` with a receipt of another pool, or a second time, does nothing. After an error, a later `withdraw` with the same receipt completes the withdrawal.
  - No method needs a key of the identity of the creator, and two submissions of one creator share no key (FR-004).
- Errors of `NostrIntentPool`: `Relay` (the relays), `Sign` (an event does not sign), `NotAccepted` (no relay took the event), `Upload` and `Delete` (the Blossom server), and `NoAnnouncementKeys` (the pool has no Nostr key to sign an announcement). `NotAccepted`, `Upload` and `Delete` name the event or the blob that failed, and no error holds a secret. A blob that does not decode is not an error: `submissions` leaves it out.
- Contract tests:
  - a submitted blob comes back the same from `submissions`;
  - a submission is not listed after its `expires_at`;
  - a withdrawn submission is not listed, and a second `withdraw` is not an error;
  - two submissions have different withdrawal tokens;
  - an announcement comes back from `announcements` the same;
  - a blob with another version byte is not listed.

## TransactionSubmitter

Sends a proved transaction to the AnomaVerifier, and pays its gas from the gas address of the solver.

```rust
pub trait TransactionSubmitter {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The address that pays the gas, as the announcement names it.
    fn submitter(&self) -> Address;

    /// The gas of the transaction at the latest block, or `Reverts` with the decoded error of the verifier.
    async fn estimate(&self, transaction: &Transaction) -> Result<u64, Self::Error>;

    /// Sends the transaction, and returns its hash without waiting for a block.
    async fn send(&self, transaction: &Transaction) -> Result<TxHash, Self::Error>;

    /// The status of a sent transaction: pending, in a block (with its status and its gas), or unknown to the RPC.
    async fn status(&self, hash: TxHash) -> Result<SentStatus, Self::Error>;

    /// Signs the EIP-712 digest of an announcement with the key of the gas address.
    async fn sign_announcement(&self, digest: B256) -> Result<Signature, Self::Error>;
}
```

- Implementations: `AlloySubmitter` (`crates/solver-service`), with an alloy provider of the settlement chain and a local signer from a keystore or a private-key file; `MemorySubmitter` for unit tests, which records the transactions and returns the outcome that the test sets.
- Guarantees: `send` sends the transaction as it is; `estimate` and `send` use the chain ID of the deployment.
- Errors: `Reverts { error }`, with `PreExistingNullifier`, `NonExistingRoot` and the other errors of the verifier decoded with the bindings; `WrongChain`, if the chain ID of the provider is not the settlement chain of the deployment; `InsufficientFunds` for the gas; `Sign`, if the gas key does not sign; `Transport` for the other errors of the settlement chain.
- Contract tests: a valid transaction gives an estimate and a receipt in a block; a transaction with a spent nullifier gives `Reverts { PreExistingNullifier }` from `estimate`; `status` of an unknown hash gives unknown; the signature of an announcement recovers `submitter()`.

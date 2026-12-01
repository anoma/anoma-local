# Contract: Libraries

**Decisions**: D4, D5, D6, D7, D8, D9, D10 in [research.md](../research.md)

The signatures are a sketch; the names and the errors are the contract.

## The wallet library

The operations of [001 contracts/library.md](../../001-identity-and-keys/contracts/library.md) change as below. `WalletParts` takes a list of pools instead of one, and `solver` becomes a `SolverChoice` for each operation.

```rust
pub struct SolverChoice {
    /// The chosen solvers, by the identifier string of an announced solver or by their payload keys.
    pub solvers: Vec<SolverRef>,
    /// Encrypts the payloads also to the open keys (D5).
    pub open: bool,
}
```

| Operation | Result | Requirements |
| --- | --- | --- |
| `transfer`, `send_moves`, `mint`, `cancel_intent` | As in spec 001, with a `SolverChoice`. The fee payload goes to each chosen solver and, if open, to the open keys. Each pool gives a receipt, and the wallet keeps a submission record. | FR-002, FR-007, FR-009 |
| `create_intent(from, offer, want, fee: Option<(Kind, u128)>, choice)` | As in spec 001, with the intent payload of version 1 and its optional explicit fee. | FR-008, FR-028 |
| `open_disclosure(&submission)` | The text that the wallet shows before it sends an open submission: the terms, the offer, the receiver and the fee that each party then reads. | FR-025 |
| `fee_warnings(&choice, &fees)` | Each chosen solver whose announced minimum fee is above the fee, for that type of submission and kind. | FR-021, FR-028 |
| `solvers()` | The valid announced solvers of all pools, the latest of each identifier, with their keys, logics, minimum fees and gas address. | FR-019, FR-020, FR-021 |
| `submissions()` | The submission records, with the pools that they left. | FR-003 |
| `resend_submission(blob_hash, pools)` | Puts the same blob in the pools and keeps their receipts. | FR-003 |
| `withdraw_submission(blob_hash)` | Asks each pool of the record to drop the submission. The state stays open. | FR-005 |
| `solver_records()` | For each chosen solver, its submissions with their states and their times to settle. | FR-029 |

The scan of spec 001 also sets the state of each submission record ([data-model.md](../data-model.md), Submission record).

Errors, added to `anoma_wallet::Error`:

- `NoSolver`: a submission with no chosen solver that is not open.
- `UnknownSolver { identifier }`: no valid announcement of that identifier in the pools.
- `InvalidAnnouncement { identifier, reason }`: for a solver that the user names, with the reason of [formats.md](formats.md).
- `SubmissionClosed { blob_hash, state }`: a resend of a settled or void submission.
- `UnknownSubmission { blob_hash }`.

Guarantees:

- Each submission record holds the withdrawal token of each pool, and the token never goes into a log, an error or the output.
- No operation except `resend_submission` puts a submission in a pool again (FR-003).
- The wallet resolves each announced solver when it lists them, not only the chosen one (D8).

## The solver library

`crates/solver` stays a library with no network and no chain.

| Item | Change | Requirements |
| --- | --- | --- |
| `Solver` | Gets `minimum_fees`, and creates the surplus and the fees for an external identity that the caller gives (D7), in place of `owner` and `owner_value_ref`. | FR-013, FR-027, FR-028 |
| `Solver::solve(prover, submissions, root, spent)` | Takes `PooledSubmission`s and the set of spent and in-flight nullifiers. It reads the payloads for its keys and for the open keys, accepts intent payloads with an explicit fee and fee payloads, skips each submission with a logic ref outside its logics and each submission below its minimum fee, and returns the balanced partial transaction and the blob hashes of the submissions that it fills. | FR-012, FR-013, FR-024, FR-026, FR-028 |

Errors stay those of today, and the skipped submissions are not errors: `solve` returns the reason for each one, so the service can log it with no secret.

## The solver service

`crates/solver-service` runs the rounds of D6 through the library below; the binary is in [cli.md](cli.md).

```rust
pub struct SolverService<W, P: IntentPool, S: TransactionSubmitter> {
    /* the wallet of the identity, the pools, the submitter, the solver, the prover and the wrapper, the options */
}

impl<W, P: IntentPool, S: TransactionSubmitter> SolverService<W, P, S> {
    /// One round: read, check, choose, prove, check again, send. Returns what it did.
    pub async fn round(&mut self) -> Result<RoundReport, Error>;

    /// Builds, signs and puts the announcement in each pool.
    pub async fn announce(&mut self) -> Result<(), Error>;
}
```

- `RoundReport`: the number of submissions read, skipped by reason, and filled, and the hash of the sent transaction, if any.
- Errors: `Wallet`, `Pool`, `Submitter`, `Prover`, `Solver`, each with its source. An error of one pool does not stop the round: the round reads the other pools and reports the error.
- Guarantees: the service sends no transaction with a nullifier that its wallet saw on chain at the second scan or that is in flight (FR-014); it signs an announcement only with the keys of the current key event of its identity (D8).

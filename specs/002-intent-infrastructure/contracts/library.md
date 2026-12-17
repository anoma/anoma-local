# Contract: Libraries

**Decisions**: D4, D5, D6, D7, D8, D9, D10 in [research.md](../research.md)

The signatures are a sketch; the names and the errors are the contract.

## The wallet library

The operations of [001 contracts/library.md](../../001-identity-and-keys/contracts/library.md) change as below. `WalletParts` takes a list of pools instead of one, and `solver` becomes a `SolverChoice` for each operation that sends. `WalletParts::move_solvers` is the `SolverChoice` of the moves that the scan sends for late resources; with no solver and not open, the scan reports each late resource as not sent.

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
| `transfer`, `send_moves`, `mint`, `cancel_intent` | As in spec 001, with a `SolverChoice`. The fee payload goes to each chosen solver and, if open, to the open keys. Each pool gives a receipt, and the wallet keeps a submission record. The result names the submission by its blob hash, with the latest end of its pool lifetimes and each pool that refused it. | FR-002, FR-007, FR-009 |
| `send_with_fee` of spec 001 | As in spec 001, with a `SolverChoice`. It puts the submission in the pools and returns their receipts, and it fails if a pool refuses it. It keeps no submission record. | FR-009 |
| `create_intent(from, offer, want, fee: Option<Tokens>, alternative_to, choice)` | As in spec 001, with the intent payload of version 1 and its optional explicit fee. A fee with the quantity 0 is no fee. | FR-008, FR-028 |
| `open_disclosure(&Disclosed)` | A function of the crate, not a method of the wallet: the text that the wallet shows before it sends an open submission, with what each party then reads. For an intent: the terms, the offer, the receiver and the fee. For a partial transaction that leaves a fee: the fee only. | FR-025 |
| `fee_warnings(&choice, submission_type, fee)` | Each solver that the user chose by its identifier string and whose latest valid announcement does not take the fee, for that type of submission and kind. A solver chosen by its payload keys has no announcement to compare. | FR-021, FR-028 |
| `solvers()` | The valid announced solvers of all pools, the latest of each identifier, with their keys, logics, minimum fees and gas address. | FR-019, FR-020, FR-021 |
| `payload_keys(&choice)` | The payload keys of each chosen solver, then the open keys if the choice is open. For a solver chosen by its identifier string, the keys come from its latest valid announcement, and the wallet checks each announcement of the pools (D8). | FR-007, FR-021 |
| `check_announcement(&announcement)` | The four checks of D8, or `InvalidAnnouncement` with the reason of the first check that fails. | FR-020 |
| `submissions()` | The submission records, with the pools that they left. | FR-003 |
| `resend_submission(blob_hash)` | Puts the same blob in each pool of the wallet, and adds the receipt of each pool that takes it to the record. If no pool takes it, the record does not change and the error of the first pool comes back. | FR-003 |
| `withdraw_submission(blob_hash)` | Asks each pool of the wallet to drop the submission, with each receipt of the record, and returns the index and the error of each pool that fails. The state stays open. | FR-005 |
| `solver_records()` | For each chosen solver, its submissions with their states and their times to settle. An identifier string with its inception and the same string without it name one solver. | FR-029 |

The scan of spec 001 also sets the state of each submission record ([data-model.md](../data-model.md), Submission record).

Errors, added to `anoma_wallet::Error`:

- `NoSolver`: a submission with no chosen solver that is not open.
- `NoPool`: a submission with no pool to put it in.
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
| `Solver` | Gets `minimum_fees`, and creates the surplus and the fees for an external identity that the caller gives, `surplus_owner` (D7), in place of `owner` and `owner_value_ref`. It also tries `earlier_keys`, the keys of the earlier key events of its identity, and `open_keys`, which `None` turns off. | FR-013, FR-026, FR-027, FR-028 |
| `Solver::solve(prover, submissions, root, spent)` | Takes `PooledSubmission`s and the set of spent and in-flight nullifiers. It reads the payloads for its keys and for the open keys, accepts intent payloads with an explicit fee and fee payloads, skips each submission with a logic ref outside its logics and each submission below its minimum fee, and returns the balanced partial transaction and the blob hashes of the submissions that it fills. | FR-012, FR-013, FR-024, FR-026, FR-028 |

Errors stay those of today, and the skipped submissions are not errors: `solve` returns the reason for each one, so the service can log it with no secret.

## The solver service

`crates/solver-service` runs the rounds of D6 through the library below; the binary is in [cli.md](cli.md).

```rust
pub struct SolverService<S, K, C, P, Q, W, T> {
    /* the wallet of the identity (with the store S, the key state reader K, the chain reader C and an empty list of
       pools P), the pools Q that it reads, the root proof wrapper W, the submitter T, the options of the rounds */
}

impl<S, K, C, P, Q: IntentPool, W: RootProofWrapper, T: TransactionSubmitter> SolverService<S, K, C, P, Q, W, T> {
    /// One round: read, check, choose, prove, check again, send. Returns what it did.
    pub async fn round(&mut self) -> Result<RoundReport, Error>;

    /// Builds, signs and puts the announcement in each pool. Returns its sequence number and the error of each pool
    /// that refuses it.
    pub async fn announce(&mut self) -> Result<AnnouncementReport, Error>;
}
```

The wallet of the service puts nothing in a pool, so it has no pools: the service reads its pools itself.

- `RoundReport`: the number of submissions that the pools listed, of copies of a blob hash, of blobs above `--max-submission-bytes`, of submissions above `--max-submissions`, and of submissions that the round checks; the error of each pool that fails; whether the round solved, or found no new submission and no new nullifier; the skipped submissions by reason; the filled submissions; the hash of the sent transaction, or why the round sent none (a spent nullifier at the second scan, or a revert).
- Errors: `Wallet`, `Solver`, `Prove`, `Submitter`, each with its source, and `NoKeyEvent` and `OwnerSignature` for the announcement. An error of one pool does not stop the round or the announcement: they use the other pools and report the error.
- The verification of a proof is kept across rounds, so the service verifies each proof one time ([data-model.md](../data-model.md), State of the solver service).
- Guarantees: the service sends no transaction with a nullifier that its wallet saw on chain at the second scan or that is in flight (FR-014); it signs an announcement only with the keys of the current key event of its identity (D8).

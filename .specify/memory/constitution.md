# anoma-local Constitution

anoma-local is a full stack to build and run general, privacy-preserving, intent-centric applications on an EVM chain.

## Core Principles

### I. Permissionless Intent Infrastructure

- A developer MUST be able to deploy an intent-centric application without bespoke off-chain infrastructure: the stack gives the intent pools, the solvers, the indexing and the transport.
- Anyone MUST be able to run each of these services, and a user MUST be able to switch to another provider of each.
- No component may hold an administrator key or a key that reads the data of other users.

Rationale: a designated trusted party is a point of failure and of censorship.

### II. Intent-Level Composability

- Applications compose at the level of intents, not of transactions.
- All applications MUST share one verifier, one commitment tree and one nullifier set, so that transactions of different applications compose into one transaction.
- The protocol MUST NOT make an intent or an unbalanced transaction expire, and any number of them MUST be able to be open at the same time.
- An application MAY add an expiry in its own logic, for example with a call that checks the block time.

Rationale: composition across applications needs shared state, and solvers need time to compose.

### III. Information Flow Control

The developer and the user can state what each party learns, at three levels:

- State: resources are shielded. No design may make the owner, the quantity or the label of a resource public. The logic ref of each resource is public, so a resource hides only among the resources of the same logic.
- Intent: only the solvers that the creator chooses can read an intent.
- Network: the transport MUST show addresses and timing only to peers that the user trusts.

A remote provider MUST learn only what the user gives it.

Rationale: privacy is the purpose of the stack, and a leak at one level undoes the others.

### IV. Client-Side Proving

- The user's device MUST make every proof that takes witness data, so the witness never leaves the device.
- Only proofs whose inputs are already zero-knowledge proofs, such as aggregation proofs and the wrap for on-chain verification, MAY be outsourced, and outsourcing is optional.
- Each change to a circuit reports its proving time on a reference device.

Rationale: a prover that sees the witness learns everything, and a proof that is too slow is not used.

### V. Cheap, Immutable Verification

- The verifier on the EVM MUST have no owner, no proxy and no upgrade path. A change is a new deployment.
- Each change to the verifier or to the public inputs reports its measured gas.

Rationale: no one can change the rules after deployment, and every transaction pays the gas.

### VI. Interfaces With Several Implementations

- Each part of the stack MUST have a defined interface with its inputs, outputs, errors and guarantees.
- Callers depend only on the interface, so an implementation can be replaced without a change to its callers.
- A spec defines each interface in its `contracts/` folder, and every implementation passes the same contract tests.

Rationale: transports, providers and provers change, and their callers should not.

### VII. Simplicity

- One mechanism per concern, and the simplest design that meets the requirements.
- An application or wallet feature MUST NOT need a protocol change.

Rationale: each mechanism must be reviewed, tested and secured.

### VIII. Legibility

- An outside reader understands the project without help.
- Specs, docs, code and comments are concise, in Simplified Technical English, with the detail that fits their place: a spec states behaviour, a plan states the design, a comment states a constraint.
- Names are explicit and descriptive, one thing has one name, and the names follow `CONTEXT.md`.
- In Markdown, one paragraph per line.

Rationale: auditors, application developers and new contributors must understand the project from its documents.

### IX. Tests

- New code MUST have full unit test coverage: each behaviour and each error path. Gaps in existing code are tasks, not conflicts.
- The tests form a pyramid: many fast unit tests, fewer integration tests that check parts through their interfaces (VI), and few end-to-end tests that prove and settle a whole transaction.
- Tests follow the code style guide.

Rationale: the correctness of a privacy stack cannot be checked in production.

### X. Security

- Each spec MUST state its threat model: the adversary, what it controls, and the non-goals.
- A change MUST NOT weaken a cryptographic guarantee.
- Cryptography MUST use reviewed primitives and libraries. A new construction MUST have a written rationale.
- Code that handles secrets MUST NOT log them, and SHOULD run in constant time where an adversary can measure it.
- A production deployment MUST have verifying keys from a multi-party setup and an independent security review that covers each new construction.

Rationale: one flaw can expose every user, and an immutable verifier cannot be patched.

### XI. Compatibility

- Each format and interface that more than one party or version reads MUST have a version.
- A new version MUST still read the data of every earlier version that exists, such as resources and blobs on chain.
- A new verifier deployment MUST come with a migration path for the resources under the earlier one.

Rationale: data on chain stays forever, and users must not lose access to it.

## The Stack

- Circuits in Noir for the resource machine.
- A prover on the user's device (IV).
- A verifier contract on the EVM (V).
- A wallet that holds the identity and its keys and secrets. It works with any Ethereum RPC and does not need every commitment and nullifier.
- Indexing of the events of the verifier, as a query and as a subscription.
- Intent pools on any transport.
- A privacy-preserving network layer.

## Scope

- anoma-local only: no assumptions from other Anoma deployments.
- Later goal: function privacy, which hides the logic ref of each resource, so that all applications share one anonymity set.
- Deferred: heterogeneous trust beyond what the EVM chain fixes (ordering, storage, compute), and transactions across controllers.

## Governance

- The constitution takes precedence over other practices.
- Compliance review: each plan passes the Constitution Check. A MUST or MUST NOT allows no exception. Only an amendment changes it. A plan that departs from any other rule justifies this in its Complexity Tracking table.
- A spec states which existing behaviour it changes. All other tested behaviour stays.
- Each technical decision states its rationale, its costs and its rejected options in `research.md`. Each number cites a measurement or a source.
- A change to the resource format, the public inputs or the verifier contract is a protocol change. It needs its own spec and a new deployment.
- The same sources and pinned tool versions MUST give the same circuits, keys and contracts. CI checks each committed artifact against a rebuild.
- Persistence: living spec. `spec.md` is the contract. `plan.md`, `research.md` and `tasks.md` follow from it and are regenerated when it changes.
- One command runs every check that CI runs, and it passes at each commit.
- Amendment procedure: an amendment changes this file, sets a new version and sets the last amended date.
- Versioning policy: semantic versions. MAJOR removes or redefines a principle, MINOR adds a principle or expands one, PATCH changes wording.
- License: Apache-2.0. A crate MAY link a copyleft dependency, but MUST NOT contain a copy or a change of its code.

**Version**: 1.0.0 | **Ratified**: 2026-11-26 | **Last Amended**: 2026-11-26

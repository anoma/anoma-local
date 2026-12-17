# Feature Specification: Intent Infrastructure

**Feature Branch**: `heueristik/intent-infrastructure-spec`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Intent infrastructure for anoma-local: the intent pools and the solvers that the stack gives to each application (constitution I and II). A user, or a wallet for the user, puts intents and unbalanced partial transactions in an intent pool. Only the solvers that the creator chooses can read an intent (constitution III). A solver reads the pools, matches and composes intents and partial transactions into one balanced transaction, takes its fee, makes the proofs whose inputs are already proofs (step, root and wrap proofs; constitution IV), and submits the transaction to the AnomaVerifier, so that the user needs no native asset for gas. Anyone can run a pool or a solver, and a user can switch to another one. The protocol does not make an intent or a partial transaction expire; a pool may keep a submission only for a time, and the creator can send it again. A wallet must be able to find solvers and their public keys, and to choose one. This spec owns the decisions that the identity spec 001 took for the intent infrastructure: the fee payload of a partial transaction that leaves a fee (001 research D8), the Nostr intent pool with Blossom blobs and a pool lifetime, and the solver keys that the wallet gets with --solver. The existing crates intent, intent-pool, nostr-intent-pool and solver are the start. Out of scope: the privacy-preserving network layer (a later spec), indexing and sync, the wrap and unwrap of external tokens, and transactions across controllers."

## Clarifications

### Session 2026-11-30

- Q: Can a creator let any party fill a submission? → A: Yes. The creator makes the submission open: each party can read its payload and fill it, with no key from the creator. The plan chooses the keys, for example a published key pair for the payload and a public nullifier key for the intent.
- Q: Where does a solver announce itself, and what lets a wallet judge a solver? → A: In the pools, with a signed announcement that also names the address from which the solver submits, signed by that address. No registry contract holds the announcements. (The count of the transactions that this address settled was removed on 2026-12-01; see below.)

### Session 2026-12-01

- Q: Who owns the surplus and the fees that a solver earns? → A: The solver, with an identity of spec 001 in its own wallet store, so that it can spend them, for example as liquidity or for gas. The operator moves funds out with a transfer of spec 001.
- Q: When a submission of the user leaves a pool at the end of its lifetime, what does the wallet do? → A: It shows the submission, and the user puts it in a pool again with a dedicated command. The scan does not put submissions in a pool again.
- Q: Do the minimum fees of a solver also apply to intents? → A: An intent can leave an explicit fee, but it does not have to. Each solver states its own minimum fee for intents, which can be 0, so a solver can fill intents for the surplus alone or without compensation.
- Q: Does the wallet show the number of transactions that the address of a solver settled? → A: No. Users judge solvers by trust and regulation, as in a slow game (Reusche, Goes and Della Penna, "Slow Games: Policy Enforcement under Uncertainty", 2024, section 1.2.2): the users measure over time whether a solver fills their intents, and they send later intents to another solver. The announcement keeps the signed address.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Swap tokens through a solver that the user chooses (Priority: P1)

Two users want to swap tokens. Each user creates an intent for a solver that the user chooses, and puts it in an intent pool. The solver reads its intents from the pool, finds two that balance together, fills both in one transaction and submits it. Each user receives the tokens that the intent wants, and neither user holds the native asset of the chain or sends a transaction. The solver keeps the surplus.

**Why this priority**: this is the base function of the intent infrastructure. The other stories use the same pool and the same solver.

**Independent Test**: two wallets with tokens of two kinds and no native asset each put an intent for the same solver in one pool. The solver settles both intents, and each wallet shows the tokens that it wanted.

**Acceptance Scenarios**:

1. **Given** a solver that reads a pool, **When** a user puts an intent for that solver in the pool, **Then** only that solver can read the terms, the offer and the receiver of the intent.
2. **Given** two intents for the same solver that balance together, **When** the solver runs, **Then** it fills both in one transaction that settles, the creator of each intent receives at least what its terms want, and the solver receives the surplus.
3. **Given** an intent that no other intent of the solver balances, **When** the solver runs, **Then** the intent stays open, and the solver fills it when an intent arrives that balances it.
4. **Given** an intent whose proofs do not verify, or whose payload does not describe its actions, **When** the solver runs, **Then** the solver skips it, and the other intents settle.
5. **Given** an intent that a transaction on chain filled, **When** the solver runs again, **Then** it does not fill the intent again.
6. **Given** two intents with no explicit fee that balance together, and a solver whose minimum fee for intents is 0, **When** the solver runs, **Then** it fills both, for the surplus alone or without compensation.
7. **Given** an intent whose explicit fee is below the minimum fee of the solver for intents of that kind, **When** the solver runs, **Then** the solver leaves it open.

---

### User Story 2 - Send a transaction that leaves a fee (Priority: P2)

A wallet sends a transfer or a move as a partial transaction that leaves a fee in one kind (spec 001, FR-013). A solver balances it, takes the fee and submits it. The solver learns the kind and the quantity of the fee, but not the receivers or the other quantities.

**Why this priority**: a user with no native asset can then transfer and move tokens. The identity spec needs it for each transfer and each move after a rotation.

**Independent Test**: a wallet with tokens and no native asset sends a transfer that leaves a fee. The solver submits it, the receiver gets the tokens, and the solver gets the fee.

**Acceptance Scenarios**:

1. **Given** a partial transaction that leaves a fee of a kind that the solver accepts, at or above the minimum fee of the solver, **When** the solver runs, **Then** it takes the fee, and the transaction settles.
2. **Given** a partial transaction whose fee is below the minimum fee of the solver, or of a kind that the solver does not accept, **When** the solver runs, **Then** the solver leaves it open, and the wallet shows it as not settled.
3. **Given** a partial transaction whose actions leave another quantity than its payload states, **When** the solver runs, **Then** the solver skips it.
4. **Given** intents and partial transactions that leave a fee, all for the same solver, **When** the solver runs, **Then** it composes them into one transaction.

---

### User Story 3 - Let any party fill a submission (Priority: P3)

The creator makes a submission open: each party can read its payload and fill it, with no key from the creator. Solvers compete to fill it, and the first fill that settles consumes it. An open submission needs no chosen solver, and it composes with the submissions of any solver.

**Why this priority**: an open submission does not depend on one solver, and any party, the user too, can fill it. The creator pays for this with privacy: each party reads the terms, the offer, the receiver and the fee.

**Independent Test**: a wallet puts an open intent in a pool. A solver that the wallet never chose, and that has no key from the creator, fills it, and the intent settles.

**Acceptance Scenarios**:

1. **Given** an open intent, **When** any solver reads the pool, **Then** it reads the payload and fills the intent with no key from the creator.
2. **Given** an open intent and an intent for a chosen solver that balance together, **When** the chosen solver runs, **Then** it fills both in one transaction.
3. **Given** two solvers that fill the same open intent, **When** both submit their transactions, **Then** one fill settles, and the other solver leaves the intent out or its transaction fails.
4. **Given** an open partial transaction that leaves a fee, **When** any solver runs, **Then** it can take the fee and submit the transaction.
5. **Given** an open intent, **When** any party fills it, **Then** the creator receives at least what its terms want.

---

### User Story 4 - Find a solver and choose it (Priority: P4)

The wallet lists the solvers that announce themselves in the pools: their public keys, the logics and kinds that they fill, the minimum fee of each kind, and the address from which they submit. The user chooses one or more solvers for each submission. The user can also give the public keys of a solver directly.

**Why this priority**: without it, the user must get the keys of a solver from another source, and the wallet cannot check the minimum fee before it sends.

**Independent Test**: two solvers with different fees announce themselves. The wallet lists both, the user chooses one, and only that solver fills the intent.

**Acceptance Scenarios**:

1. **Given** two solvers that announce themselves, **When** the wallet lists the solvers, **Then** it shows each solver with its public keys, its logics and kinds, its minimum fees, and its address.
2. **Given** an announcement that the solver did not sign, that names the keys of another solver, or that names an address that did not sign it, **When** the wallet lists the solvers, **Then** it does not list that announcement.
3. **Given** a solver that makes a new announcement, **When** the wallet lists the solvers, **Then** it shows only the latest announcement of that solver.
4. **Given** an intent for two chosen solvers, **When** both solvers run, **Then** either one can fill it, and it settles one time.
5. **Given** a chosen solver that settles some submissions of the user and leaves others open, **When** the user looks at that solver in the wallet, **Then** the wallet shows which of the user's submissions for it settled, after how long, and which stay open.

---

### User Story 5 - Run a pool or a solver, and change to another one (Priority: P5)

Anyone runs a pool or a solver with the stack alone. A user can use any pool and any solver, and can change to another one at any time. A user whose submissions no solver takes can run a solver for the user's own submissions.

**Why this priority**: constitution I. No designated party may be a point of failure or of censorship.

**Independent Test**: a new operator starts a pool and a solver. A wallet changes to them with a change of its configuration only, and a swap settles.

**Acceptance Scenarios**:

1. **Given** a new pool and a new solver, **When** a wallet uses their addresses and keys, **Then** its submissions settle as with any other pool and solver.
2. **Given** a solver that does not fill an intent, **When** the user gives the intent to another solver, **Then** the other solver can fill it. The first solver can still fill its copy, so the first fill that settles consumes the offered resources, and the other one fails.
3. **Given** a user whose submissions no solver takes, **When** the user runs the solver for the user's own submissions with an address that pays the gas, **Then** the submissions settle.
4. **Given** a pool that dropped a submission after its lifetime, **When** the creator puts the submission in a pool again with the command of the wallet for it, **Then** a solver can fill it, while no transaction has consumed its resources.

---

### Edge Cases

- The creator wants to withdraw an intent: the creator asks the pool to drop it, but a solver that already has it can still fill it. Only a transaction that consumes the offered resources closes the intent, for example a move (spec 001, FR-012).
- Two submissions consume the same resource, for one solver or for two: the first that settles consumes the resource, and the other one fails. A solver does not put both in one transaction.
- A resource of a submission is spent after the check of the solver and before its transaction is in a block: the whole transaction reverts, and the solver pays the gas. The other submissions of that transaction stay open, so the solver can submit them again without the spent one.
- A chosen solver does not fill an intent: the intent stays open until the user gives it to another solver or consumes its resources. The proofs bind the payload, so to give the intent to another solver, the device of the user proves again the resource that carries the payload.
- A pool drops or delays a submission or an announcement: the wallet puts each submission in more than one pool, and the solver reads more than one pool.
- A party puts many or large submissions in a pool: each solver sets the largest submission and the number of submissions that it checks, and skips the rest. Each pool sets its own rules.
- A party puts submissions in a pool whose quantities make the choice of the solver hard: the solver searches for a choice for a limited time, and then fills the best choice that it found, or no submission.
- An announcement names the address of another solver: the wallet does not list it, because that address did not sign it.
- A solver raises its minimum fee: the submissions with a lower fee stay open. The user sends a new submission of the same resources with a higher fee, and the first that settles consumes the resources.
- Two solvers fill the same open submission: the first fill that settles consumes it. The other solver loses the gas of its transaction, or it leaves the submission out after it sees the nullifier on chain (FR-014). The creator receives what its terms want one time.
- A party copies the transaction of a solver and submits it first: the transaction is the same, so the solver still receives the surplus and the fees, and the copy only pays the gas.
- A block producer delays or leaves out the transaction of a solver: the transaction settles later or not at all. No party can change it, because the proofs bind its actions to the chain and the verifier.
- A submission holds actions of an application whose logic the solver does not fill: the solver skips it, and the pool keeps it for a solver that fills that logic.
- A solver reads a submission or a payload of an earlier version: it reads each earlier version that exists (FR-011).

## Requirements *(mandatory)*

### Functional Requirements

Intent pools:

- **FR-001**: The stack MUST give an intent pool that any party can run. A pool holds the submissions of any application until their lifetime ends: intents, and partial transactions that leave a fee. A pool MUST NOT check, decrypt or change a submission.
- **FR-002**: A wallet MUST be able to put a submission in any number of pools, and a solver MUST be able to read any number of pools.
- **FR-003**: Each pool MUST state the lifetime of its submissions, and the wallet MUST know when each of its submissions leaves a pool. The protocol MUST NOT make a submission expire (constitution II): after a pool drops a submission, the creator can put it in a pool again, and a solver that has it can still fill it. The wallet MUST show each of its submissions that is not settled or void and that left a pool. It MUST put a submission in a pool again only with an operation of its own, which the user runs; no other operation of the wallet, the scan too, does it.
- **FR-004**: No data in a pool may show which chosen solvers can read a submission, and no key may link two submissions of one creator. Each party can see that a submission is open.
- **FR-005**: The creator MUST be able to ask a pool to drop a submission. The wallet MUST NOT show this as a cancel: only a transaction that consumes the offered resources closes an intent.
- **FR-006**: Wallets and solvers MUST be able to use a pool on another transport with no change of their own (constitution VI, The Stack).

Payloads:

- **FR-007**: The creator MUST be able to make each submission readable either by one or more solvers that the creator chooses and by no other party, or by each party as an open submission (constitution III).
- **FR-008**: The payload of an intent MUST give the solver what it needs to fill the intent: the terms, the offer, the receiver, the key that opens the intent, the explicit fee if the intent leaves one, and what opens the delta of its actions. It MUST NOT give a key that opens any other resource of the creator.
- **FR-009**: The payload of a partial transaction that leaves a fee MUST give the solver only the kind and the quantity of the fee, and what opens the delta of its actions. The solver MUST NOT learn the receivers or the other quantities from it.
- **FR-010**: The proofs of the creator MUST bind each payload, so that no solver and no pool can change or remove it.
- **FR-024**: Any party MUST be able to read the payload of an open submission and fill it, with no key from the creator. The creator of an open intent still receives at least what its terms want (FR-017).
- **FR-025**: Before the wallet makes a submission open, it MUST tell the user what each party then reads: the terms, the offer, the receiver and the fee.
- **FR-011**: Each payload, each submission and each solver announcement MUST have a version, and solvers and wallets MUST read each earlier version that exists (constitution XI).

Solvers:

- **FR-012**: The stack MUST give a solver that any party can run. The solver reads its pools, finds the submissions for its keys, checks each payload against its actions, verifies their proofs, chooses submissions that balance together, takes its surplus and its fees, makes the proofs whose inputs are proofs, and submits the transaction to the verifier.
- **FR-013**: The solver MUST skip a submission whose payload does not describe its actions, whose proofs do not verify, whose logic it does not fill, or whose fee is below the minimum fee that the solver states for that type of submission and that kind. The other submissions MUST still settle.
- **FR-014**: Before it submits a transaction, the solver MUST check on chain that no nullifier of the transaction is spent. It MUST NOT fill a submission again after a transaction on chain consumed one of its resources.
- **FR-015**: The device of the creator MUST make each proof that takes the keys or the resources of the creator. The solver proves only the actions that fill intents, from what their payloads give, and the actions that create its surplus and its fees (constitution IV).
- **FR-016**: The solver MUST pay the gas of each transaction that it submits, so that no creator needs the native asset of the settlement chain.
- **FR-017**: The creator of each intent MUST receive at least what its terms want. The solver MUST receive only the surplus and the fees.
- **FR-026**: A solver MUST read the open submissions of its pools next to the submissions for its keys, and it MUST be able to compose both in one transaction.
- **FR-018**: A user MUST be able to run the solver for the user's own submissions only, with an address that pays the gas (constitution I).
- **FR-027**: The solver MUST create its surplus and its fees for an identity of spec 001 that it holds in its own wallet store, so that it can spend them, for example to fill intents from its own tokens or, when the unwrap of external tokens exists, to fund its gas. The operator MUST be able to move them to another identity with a transfer of spec 001.
- **FR-028**: An intent MAY leave an explicit fee in one kind, which its payload states; the creator chooses. A solver MUST state its minimum fees for intents apart from its minimum fees for partial transactions that leave a fee, and each minimum can be 0. A solver whose minimum fee for intents is 0 fills intents with no explicit fee, for the surplus alone or without compensation, by its own rule.
- **FR-029**: The wallet MUST keep, for each solver that the user chose, the user's submissions for it, and whether and when each one settled, and show them, so that the user can judge the solver over time and choose another one. These records stay on the device of the user.

Solver announcements:

- **FR-019**: A solver MUST be able to announce itself in the pools that it reads: its public keys, the logics and kinds that it fills, the minimum fee of each kind that it accepts for intents and for partial transactions that leave a fee (FR-028), and the address from which it submits transactions. No registry contract holds the announcements.
- **FR-020**: The keys of the solver and the address that it names MUST sign each announcement, so that no other party can change it, announce keys in the name of the solver, or claim the address of another solver. The latest announcement of a solver replaces its earlier ones.
- **FR-021**: The wallet MUST list the announced solvers and let the user choose one or more of them for each submission. The wallet MUST also accept the public keys of a solver that the user gives directly.

General:

- **FR-022**: No pool and no solver may hold an administrator key, or a key that reads the submissions for other solvers (constitution I).
- **FR-023**: This feature MUST NOT change the resource format, the circuits, the public inputs or the verifier contract (constitution VII).

### Changes to Existing Behaviour

- The intent payload gets a version (FR-011) and an optional explicit fee (FR-028). No deployment exists, so no stored payload changes. The `intent new` command of spec 001 gets an optional fee.
- The Nostr intent pool: each submission gets a version, and the pool carries the announcements of solvers (FR-011, FR-019).
- The solver becomes a service: it reads its pools, checks the nullifiers on chain, makes the step, root and wrap proofs, submits the transaction, and drops the submissions that the transaction filled (FR-012, FR-014). Today it returns a balanced partial transaction, and its caller proves and sends it.
- Spec 001 decided the fee payload (001 research D8), the Nostr pool with Blossom blobs and a pool lifetime, and the solver keys that the wallet gets with `--solver`. This spec owns these decisions now. Spec 001 uses them as they are, and the plan of this spec takes over their design records.
- The solver also reads and fills open submissions (FR-024, FR-026). Today it reads only the payloads for its own keys.
- The wallet of spec 001 gets a command that puts a submission in its pools again (FR-003). Its scan does not do it.
- The solver keeps its surplus and its fees with an identity of spec 001 (FR-027). Today it holds a nullifier key and discovery keys of its own, with no rotation and no restore.
- In `CONTEXT.md`, the intent pool holds **submissions**: intents and partial transactions that leave a fee. The glossary gets the open submission, the fee payload, the solver announcement and the pool lifetime.
- The payloads for solvers no longer appear in the events of the verifier: the wallet gives them the deletion criterion that the verifier does not emit (plan, research D11).
- The wallet of spec 001 takes more than one pool and more than one solver, and it can make a submission open (FR-002, FR-007).
- No other tested behaviour changes. The intent logic, the terms, the matcher and the discovery stay as they are.

### Key Entities

- **Intent pool**: a place where creators put submissions and solvers read them. It checks nothing, and it keeps each submission for its lifetime.
- **Submission**: the proved actions of one intent or of one partial transaction that leaves a fee, with the payloads for the chosen solvers.
- **Intent**: an ephemeral resource whose label is the hash of its terms (`CONTEXT.md`). The action that consumes it must create the resource of its terms.
- **Partial transaction that leaves a fee**: an unbalanced partial transaction whose actions leave a fee of one kind, and that has no intent. A transfer and a move of spec 001 are such transactions.
- **Open submission**: a submission that each party can read and fill, with no key from the creator (FR-024).
- **Intent payload**: what a solver needs to fill an intent (FR-008).
- **Fee payload**: what a solver needs to take the fee of a partial transaction (FR-009).
- **Solver**: a party that fills submissions, takes the surplus and the fees for its identity of spec 001, makes the proofs whose inputs are proofs, and submits transactions.
- **Solver announcement**: the signed record of a solver in a pool: its public keys, the logics and kinds that it fills, its minimum fee of each kind, and the address from which it submits.
- **Surplus**: what is left of a kind after the solver fills the chosen intents. The solver creates it for itself.
- **Fee**: the quantity of one kind that a partial transaction leaves for the solver. An intent can also leave one (FR-028).
- **Pool lifetime**: how long a pool keeps a submission.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the acceptance test, two users with no native asset swap tokens through a solver that they chose from its announcement. Both intents settle in one transaction, and the solver receives the surplus.
- **SC-002**: In the acceptance tests, a party that has each submission of the pool and no key of a chosen solver reads no terms, offer, receiver or fee of any submission.
- **SC-003**: In the acceptance test with 8 intents that balance together and 8 partial transactions that leave a fee, all for one solver, plus one submission with a changed proof and one whose resource is already spent, each of the 16 valid submissions settles.
- **SC-004**: In the tests, the solver submits no transaction that holds a nullifier that was on chain at its check.
- **SC-005**: A new operator starts a pool and a solver from the stack alone, and a wallet uses them after a change of its configuration only.
- **SC-006**: A submission that a pool dropped, and that the creator puts in a pool again, settles. An intent stays fillable while its resources are unspent.
- **SC-007**: A user whose submissions no solver takes settles them with the solver of the stack and a funded address.
- **SC-008**: The time and the data volume for one solver to read and check 10, 100 and 1,000 submissions are measured on the reference device, and the plan reports them.
- **SC-009**: The gas and the data size of a transaction with 2 and with 8 submissions are measured, and the plan reports them, so that a solver can set its minimum fees on any settlement chain.
- **SC-010**: The proof system and the verifier contract are the same before and after this feature.
- **SC-011**: In the acceptance test, a solver that the creator never chose, and that has no key from the creator, fills an open intent and an open partial transaction that leaves a fee.
- **SC-012**: In the acceptance test with two solvers that fill the same open intent, one fill settles, and the creator receives what the terms want one time.
- **SC-013**: In the acceptance test, the wallet lists two announced solvers with their addresses, it does not list an announcement whose address did not sign it, and it shows for a chosen solver which of the user's submissions settled and which stay open.

## Threat Model

Adversaries and what they control:

- A pool operator, with its relays and blob servers: it sees each submission and each announcement, its size and its time, and the network address of each party. It can drop, delay or hold back submissions and announcements.
- A chosen solver: it reads the payloads for its keys. It can hold back or delay a fill, and it can publish what it read.
- Any other party with access to a pool, other solvers too: it reads the actions of each submission.
- A party that publishes false announcements, or many or large submissions.
- A block producer, or a party that watches the transactions before they are in a block: it can delay, order or copy a transaction.
- An observer of the chain: it sees each transaction and the address that submits it.

Guarantees:

- Only the chosen solvers can read the payload of a submission that is not open (constitution III).
- The creator of an intent receives at least what its terms want, also when the intent is open. A solver receives only the surplus and the fees.
- No solver and no pool can change or remove a payload or an action of a submission.
- No key links two submissions of one creator, and no data in a pool shows which solver can read a submission.
- No party can change a transaction of a solver. A copy of it gives the same result.
- No party can announce keys or an address in the name of another solver.
- A submission that fails does not stop the other submissions.
- No solver can stop a user from settling, because the user can run a solver.

Accepted risks:

- A chosen solver learns the terms, the offer, the receiver, the fee and what opens the deltas of its submissions, and it can publish them. It can also hold an intent and fill it at a later time that it chooses, while the resources are unspent.
- The actions of each submission are public in the pool before they settle, as the chain shows them later: the nullifiers, the commitments, the logic refs and the deltas. An intent that never settles shows them too, and a later transaction that consumes the same resource links to it.
- Each pool sees the network address and the time of each request (spec 001, Threat Model).
- Anyone can put many or large submissions in a pool, and each solver reads each submission, because the pool cannot see which solver a submission is for.
- A solver pays the gas of a transaction that reverts, for example when a resource is spent after the check.
- A party that takes the machine of a solver can spend the balance of the solver's identity and the native asset of its address. The operator limits the loss when it moves funds to another identity. A later feature can keep the signing keys of the solver on another machine that only signs, as a remote signer of an Ethereum validator does.
- A solver can announce low fees and never fill, only to read intents. A user finds this out only over time, from the records of the wallet (FR-029), and then chooses another solver; the solver can still read the intents that it already has.
- An announcement links the keys of a solver to the address from which it submits.
- An open submission shows its terms, its offer, its receiver and its fee to each party.
- Each payload stays in the input data of the transaction that settles it, because the verifier hashes the app data. A party that later learns the keys of a chosen solver reads the payloads of its earlier submissions from the chain, and each party reads the payloads of open submissions there.
- Solvers race for open submissions. A solver whose fill comes second pays the gas of its failed transaction, unless it sees the nullifier first.
- Only a solver that reads all of them can compose submissions: two intents for two different solvers do not settle in one transaction. Open submissions compose with the submissions of any solver.
- A user who runs a solver for the user's own submissions links them to the address that pays the gas.

Non-goals:

- The privacy-preserving network layer: a later spec.
- Indexing and sync.
- The wrap and unwrap of external tokens.
- Transactions across controllers.
- Matching of intents of application logics other than the token logic and the intent logic: the spec of application development.
- Protection against spam beyond the rules of each pool and each solver.
- Measurements of solvers that users share with each other, and a reputation of solvers on chain.

## Assumptions

- The users are developers and early users who run the stack, with the wallet of spec 001 or with the library.
- The solver of the stack fills intents of the intent logic over tokens of the token logic, and partial transactions that leave a fee in a token. A solver for other application logics uses the same pools and the same announcements.
- The first pool runs on Nostr relays with blobs on Blossom servers, as the existing pool does. A pool on another transport implements the same interface.
- A solver runs on a machine that can make the wrap proof, whose setup needs about 8 GB of memory (`README.md`, Checks).
- An open submission needs no change to the circuits: each party can read its payload with a key pair that each party knows, for example the key pair whose secret key is 1, and its intent uses a nullifier key that the payload gives. The plan chooses these keys.
- The verifier keeps each historical commitment tree root, so a submission stays valid until a transaction consumes its resources.
- Each solver sets its minimum fees from the cost of a transaction on the settlement chain and from the price of its native asset. The settlement chain is usually a chain with lower fees than Ethereum mainnet, such as a rollup, whose cost also depends on the size of the transaction data. How a solver sets its fees is its own choice.
- A solver submits to one settlement chain (spec 001, Key Entities).
- The solver uses the wallet library of spec 001 for its identity.

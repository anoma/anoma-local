# Feature Specification: Identity and Keys

**Feature Branch**: `heueristik/identity-spec`

**Created**: 2026-11-26

**Status**: Draft

**Input**: User description: "Identity and key management for the anoma-local wallet. A user creates an identity from one backup and receives tokens at an identifier that does not change. The user spends tokens and keeps any number of intents open at the same time. After a key theft, the user rotates the keys and keeps the tokens. The user restores every key from the backup. An issuer mints tokens of a kind that never changes. Scope: the wallet library and its CLI; resource discovery and sync are a later feature."

## Clarifications

### Session 2026-11-26

- Q: Where does a sender get the evidence that resolves an identifier to its current external identity? → A: From the chain only. The key events are on chain, and any Ethereum RPC resolves the identifier.
- Q: What does the move after a rotation do with the resources of open intents? → A: The user chooses. A rotation for a theft moves all resources and voids the open intents. A planned rotation leaves the resources of open intents under the earlier internal identity until each intent settles or the user cancels it.
- Q: When does the first key event of a new identity go on chain? → A: At the latest with the first rotation. Until then, the identifier comes with its inception key event, and the sender checks the inception key event against the identifier. The sender reads the chain first, and a key event on chain takes precedence over the inception key event that comes with the identifier.
- Q: Which keys does the wallet store keep after a rotation? → A: The current internal identity and each earlier one, so that the wallet finds and moves the late resources of earlier keys with no recovery phrase.
- Q: How does the wallet get a new unpublished external identity for an intent, if it does not store the recovery phrase? → A: The wallet store holds one derivation secret for each key event, and the wallet derives any number of unpublished external identities of that key event from it, with no recovery phrase.

### Session 2026-11-28

- Q: Why would a party that is not linked to the identity submit a move and pay its gas? → A: For a fee. The wallet sends each move as an unbalanced transaction that leaves a fee in one of the moved tokens, and the user sets the fee. A solver balances the transaction, takes the fee and submits it. Intents can also leave a surplus that a solver takes as its fee, as in the intent example of the integration tests: Alice gives 4 apples for 4 bananas, Bob gives 7 bananas for 3 apples, and the solver Sally keeps 1 apple and 3 bananas.
- Q: Who pays the gas of a rotation, if the account of the identity holds no ETH? → A: Any party can submit a rotation that the next owner key signs, and that party pays the gas. The user can use any funded address or a relayer, also when the account holds nothing. How the user pays a relayer is outside this feature.

### Session 2026-11-30

- Q: On which chain are the key events of an identity, if the stack runs on more than one chain? → A: On one home chain, Ethereum. One identity is the same on each chain. A sender resolves it from the home chain, also when the resource goes to another settlement chain, so no bridge is necessary.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Create an identity and receive tokens (Priority: P1)

A user creates an identity and writes down its recovery phrase. The user gives the identifier to a sender. To receive, the user needs no funds and sends no transaction. The wallet of the sender looks up the current external identity of the identifier and sends tokens to it. The wallet of the user shows the tokens.

**Why this priority**: each other story needs an identity that can receive tokens.

**Independent Test**: create an identity in an empty wallet with no funds, send tokens to its identifier from a second wallet, and check the balance in the first wallet.

**Acceptance Scenarios**:

1. **Given** an empty wallet, **When** the user creates an identity, **Then** the wallet shows the recovery phrase one time and the identifier, it stores no copy of the phrase, and it sends no transaction.
2. **Given** an identity, **When** a sender sends tokens to its identifier, **Then** the tokens bind its current external identity, and the wallet of the identity shows them.
3. **Given** a recovery phrase with one identity, **When** the user creates a second identity from the same phrase, **Then** no public data links the two identities.
4. **Given** an identity with no key event on chain, **When** a sender sends tokens to its identifier, **Then** the sender checks the inception key event that comes with the identifier against the identifier, and the tokens bind the external identity of the inception.

---

### User Story 2 - Spend tokens with many intents open (Priority: P2)

The user spends tokens and creates intents. Any number of intents and unbalanced transactions of the user stay open at the same time, and a solver can compose each of them with other intents at any time. This holds only for intents and transactions that consume different resources. Two that consume the same resource conflict: the first one that settles consumes the resource, and the other one fails. A resource that an open transaction creates can be consumed only after that transaction settles.

**Why this priority**: composition needs intents that stay open in parallel (constitution II). An identity design that lets one identity do only one action at a time breaks composition.

**Independent Test**: create intents over different tokens of one identity, make a transfer while the intents are open, and let a solver fill the intents in any order.

**Acceptance Scenarios**:

1. **Given** an identity with tokens, **When** the user transfers tokens, **Then** the device of the user makes each proof that takes the keys or the resources of the user, and the transfer settles.
2. **Given** open intents over different tokens of one identity, **When** the user transfers other tokens and a solver fills the intents in any order, **Then** each settles, and no action fails because of another action of the same identity.
3. **Given** two open intents of one identity that consume the same token, **When** a solver fills one of them, **Then** the other one fails, and the wallet shows it as void.
4. **Given** an intent of an identity, **When** a solver reads its payload, **Then** no key in it matches a published external identity.

---

### User Story 3 - Rotate the keys after a theft and keep the tokens (Priority: P3)

A thief copies the wallet store of the user. The user rotates the keys of the identity with the recovery phrase, and the wallet moves the tokens to the new keys. The identifier stays the same, so senders continue to use it.

**Why this priority**: a copy of the data on a device is the most probable theft, and without a rotation the thief can spend every token.

**Independent Test**: copy the wallet store, rotate with the recovery phrase, and check that the copy cannot rotate, that the tokens move to the new keys, and that a new transfer to the identifier binds the new external identity.

**Acceptance Scenarios**:

1. **Given** a full copy of the wallet store and no recovery phrase, **When** anyone tries to rotate the identity, **Then** the rotation fails.
2. **Given** an identity with tokens, **When** the user rotates with the recovery phrase, **Then** the identifier stays the same, the key state shows the new keys, and the wallet moves each token to the new keys.
3. **Given** a rotated identity, **When** a sender sends tokens to the identifier, also with the inception key event that came with the identifier, **Then** the tokens bind the new external identity.
4. **Given** a rotation, **When** the wallet sends a move, **Then** the move is a transaction apart from the rotation, no account of the identity sends it, and a solver submits it for the fee that the move leaves.
5. **Given** a rotated identity, **When** a resource for an earlier external identity arrives, **Then** the wallet moves it to the current external identity.
6. **Given** open intents of an identity, **When** the user makes a planned rotation, **Then** the intents stay open, and the wallet moves each other resource to the new external identity.
7. **Given** open intents of an identity, **When** the user rotates for a theft, **Then** the move also consumes the resources of the open intents, and the wallet lists the intents that it voided.
8. **Given** a full copy of the wallet store and no recovery phrase, **When** anyone tries to set another external identity for the identifier, **Then** the attempt fails, and senders continue to bind the external identity of the latest key event.
9. **Given** an identity whose account holds no funds, **When** the user rotates, **Then** a party that the user chooses submits the rotation and pays its gas, and the rotation succeeds.

---

### User Story 4 - Restore every key from the recovery phrase (Priority: P4)

The user loses the device. On a new device, the user gives the recovery phrase. The wallet restores each identity of the phrase with its current keys and its earlier keys, and the user spends the tokens.

**Why this priority**: without a restore, the loss of a device loses the tokens. It follows rotation, because a restore must also find the keys of earlier key events.

**Independent Test**: rotate an identity several times with tokens under each key, delete the wallet, restore from the recovery phrase alone, and spend each token.

**Acceptance Scenarios**:

1. **Given** an identity that rotated, **When** the user restores from its recovery phrase into an empty wallet, **Then** the wallet has the current keys and each earlier key, with no data from the earlier wallet.
2. **Given** a recovery phrase whose identities have no key event on chain and received no resource, **When** the user restores from it, **Then** the wallet reports that it found no identity, and it creates nothing.

---

### User Story 5 - Issue tokens of a kind that never changes (Priority: P5)

An issuer creates an issuer identity from its own recovery phrase and mints tokens. Holders and applications rely on the kind of the tokens, so the kind never changes.

**Why this priority**: tokens need an issuer, but issuers are few compared with owners.

**Independent Test**: create an issuer identity, mint tokens at two different times, and check that both mints have the same kind and that the issuer identity cannot rotate.

**Acceptance Scenarios**:

1. **Given** an issuer identity, **When** the issuer mints tokens at different times, **Then** all the tokens have the same kind.
2. **Given** an issuer identity, **When** anyone tries to rotate it, **Then** the rotation fails, because the identity commits to no next key.

---

### Edge Cases

- The user creates two intents or transactions that consume the same resource, for example two alternative offers: the first one that settles consumes the resource, the other one fails, and the wallet shows it as void.
- A thief spends a token before its move settles: the move of that token fails, and the wallet reports the token as spent by someone else.
- No solver takes the fee of a move, for example because no solver accepts its token, or the intent pool drops the move after its lifetime: the move stays open, and the wallet reports its age and whether the pool still holds it. The user sends it again, or sends a new move of the same resources with a higher fee or with the fee in another moved token. The first move that settles consumes the resources, and the other one fails.
- The user makes a planned rotation, and a thief has the earlier internal identity without the knowledge of the user: the thief can spend the resources of the open intents until they close. A user who suspects a theft rotates for a theft.
- A sender binds an earlier external identity, because its lookup is old or because the sender is malicious: the resource arrives under an earlier key, and the wallet moves it. If a thief has that key, the thief can spend the resource first.
- The terms of an intent that the user created before a rotation name an unpublished external identity of the earlier key event: the resource that fills the intent arrives under the earlier key, and the wallet moves it.
- The inception key event that comes with an identifier does not match the identifier: the wallet of the sender rejects it and sends nothing.
- The wallet of the sender cannot read the home chain: it sends nothing. It does not use the inception key event that comes with the identifier, because a rotation on the home chain can supersede it.
- The identifier string names a home chain that is not the home chain of the deployment, for example a test chain: the wallet rejects it and sends nothing.
- A provider gives a key state that does not belong to the identifier: the wallet rejects it. A provider that holds back the latest rotation can cause a sender to bind an earlier external identity.
- Two wallets of the same identity are active, for example after a restore on a second device: a resource that both spend settles one time, and the second spend fails. A second rotation for the same key event fails.
- A wallet finds on the home chain a key event of one of its identities that it did not make, for example after a rotation in another wallet store: it reports it and asks for the recovery phrase. It derives that key event from the phrase and checks that the result is the key event on the home chain. If they match, it keeps the key event and moves its resources. If they differ, it reports that someone else has the recovery phrase.
- The party that should submit a rotation does not submit it, or changes it: a changed rotation fails, because the next owner key signed the whole key event, and the user gives the same signed rotation to another party.
- The user rotates again before the moves of the previous rotation settle: the wallet moves the remaining resources to the newest external identity.
- A thief has the recovery phrase: the identity is lost. The user creates a new identity and moves the remaining resources to it, in a race with the thief.

## Requirements *(mandatory)*

### Functional Requirements

Identity and backup:

- **FR-001**: The wallet MUST create an identity from a new recovery phrase, and it MUST show the phrase to the user one time.
- **FR-002**: The wallet MUST NOT store the recovery phrase. The wallet store holds the internal identity and the derivation secret of each key event of each identity, current and earlier, encrypted with a secret that the user gives.
- **FR-003**: Each identity MUST have an identifier that stays the same through each rotation. The identifier MUST be self-certifying: anyone can check that a key state belongs to it, with no trusted party.
- **FR-004**: At each key event, an identity MUST commit to its next owner key. Only a holder of the recovery phrase can derive that key.
- **FR-005**: One recovery phrase MUST give any number of identities, and no public data may link two of them.

External identity:

- **FR-006**: Anyone MUST be able to resolve an identifier to its current external identity with any RPC of the home chain and check it against the identifier. Each rotation is on the home chain, so the home chain orders the key events. Until the inception key event is on the home chain, it comes with the identifier, and the reader checks it against the identifier. A key event on the home chain MUST take precedence over an inception key event that comes with the identifier.
- **FR-028**: An identity MUST be the same on each settlement chain. The key events of each identity MUST be on one home chain, Ethereum, and the identifier string MUST name the home chain. A sender MUST resolve an identifier from the home chain alone, also when the resource goes to another settlement chain, with no bridge and no contract on the settlement chain.
- **FR-007**: Before the wallet creates a resource for an identifier, it MUST look up the current external identity of that identifier and bind that external identity in the resource and its payloads.
- **FR-024**: The external identity of an identity MUST change only through a key event, and each key event MUST commit to the whole external identity that it sets. The current owner key alone MUST NOT change the external identity.
- **FR-026**: An identity MUST be able to receive before any of its key events is on chain, with no funds and no transaction of its own. The wallet MUST put the inception key event on the home chain no later than in the first rotation.

Spending and intents:

- **FR-008**: The owner MUST be able to spend each resource with the key that the resource binds. The device of the user MUST make each proof that takes the keys or the resources of the user (constitution IV).
- **FR-009**: The identity MUST NOT limit how many intents and unbalanced transactions of the identity are open at the same time. No action of an identity may need state that another open action of the same identity consumes. Actions that consume the same resource still conflict, as in any transaction, and only the first one settles.
- **FR-025**: For each intent of the user, the wallet MUST bind an external identity that it never publishes, so that no public data links the intent to the identifier. The wallet MUST derive these external identities from the derivation secret of the current key event, which the recovery phrase gives, so that a new intent needs no recovery phrase. The wallet MUST find, restore and move the resources of these external identities as it does for the published one.

Rotation:

- **FR-010**: The user MUST be able to rotate an identity with its recovery phrase. A rotation MUST replace each key of the current internal identity and the derivation secret, and it MUST commit to the next owner key. The wallet store keeps the earlier internal identity and derivation secret (FR-002).
- **FR-011**: A rotation MUST fail without the recovery phrase, also with a full copy of the wallet store.
- **FR-027**: Any party MUST be able to submit a key event to the home chain and pay its gas, also when the account of the identity holds nothing. The next owner key MUST sign the whole key event that a rotation sets, so that the party that submits it cannot change it.
- **FR-012**: At each rotation, the user MUST choose its reason: a theft or a planned rotation. After a rotation for a theft, the wallet MUST move each resource of an earlier internal identity to the current external identity, also the resources that open intents spend, and it MUST list the intents that the move voids. After a planned rotation, the wallet MUST move each resource that no open intent spends, and it MUST move the resources of an open intent when the user cancels the intent.
- **FR-013**: The wallet MUST send each move as a transaction apart from the rotation, and no account of the identity may send it. Each move MUST leave a fee that the user sets, in one of the moved tokens, so that a solver balances the move, takes the fee and submits it.
- **FR-014**: The wallet MUST continue to find the resources sent to an earlier external identity, and it MUST move each of them to the current external identity, with no recovery phrase.
- **FR-015**: Until each move settles, the wallet MUST show the resources that an earlier key can still spend. It MUST report each resource that someone else spent first.

Restore:

- **FR-016**: From the recovery phrase alone, the wallet MUST restore each identity of the phrase with its current keys and each earlier key, with no data from the earlier wallet.
- **FR-017**: A later version of the wallet MUST restore each identity from a recovery phrase that an earlier version created (constitution XI).

Issuer:

- **FR-018**: An issuer identity MUST come from its own recovery phrase and MUST commit to no next key, so that no one can rotate it and the kind of its tokens never changes.
- **FR-019**: When the wallet creates an issuer identity, it MUST tell the issuer that a stolen issuer key allows unlimited minting and that no rotation stops it.

Wallet:

- **FR-020**: Applications MUST be able to do each operation of this feature through the library. The command-line wallet uses only the interface of the library.
- **FR-021**: The wallet MUST NOT write a secret to a log, to an error message or to the screen, except the recovery phrase when the wallet creates it.
- **FR-022**: Each format that another party or a later version reads, such as the key state and the wallet store, MUST have a version (constitution XI).
- **FR-023**: This feature MUST NOT change the resource format, the circuits, the public inputs or the verifier contract (constitution VII).

### Changes to Existing Behaviour

- The `P256Account` and its factory change: the key state holds the whole external identity, the rotation message covers the whole key event, and the address of the account commits to the whole inception key event (FR-024, FR-026, FR-027). No account is deployed, so no data on chain changes.
- The solver also balances a transaction that leaves a fee, and takes the fee (FR-013). Its handling of intents does not change.
- No other tested behaviour changes. The feature adds the wallet, and it uses the resource format, the token logic, the intent terms, the discovery and the verifier as they are.
- In `CONTEXT.md`, the **address** of a receiver becomes its **external identity**, and it grows from the discovery keys to each public key that a sender binds (see Key Entities). The code names `GrumpkinAddress` and `ReceiverAddress` then no longer follow the glossary, so their rename is a task of the plan.

### Key Entities

The terms internal identity, external identity, identity name, signsFor and readsFor come from the identity architecture of the [Anoma specifications](https://specs.anoma.net/latest/arch/system/identity/identity.html).

- **Identity**: a party that owns resources. It has one identifier and a sequence of key events. Each key event gives it an internal identity and an external identity.
- **Identifier**: the stable, self-certifying name of an identity, which senders use. It is an identity name: the key state is the evidence that resolves it to an external identity. The identifier with the number of a key event resolves to one fixed external identity. The current external identity is the one of the latest key event that the reader knows. The identifier commits to the inception key event, so the inception key event can come with the identifier until it is on chain.
- **Key event**: a public record that sets the keys of an identity: first the inception, then each rotation. Each rotation is on the home chain, and the inception goes on the home chain no later than in the first rotation (FR-026). Each key event commits to the next owner key.
- **Home chain**: the one chain that holds the key events of each identity: Ethereum. Each settlement chain uses the identities of the home chain (FR-028).
- **Settlement chain**: a chain where the verifier settles the transactions of the stack. The home chain can also be a settlement chain.
- **Key state**: the result of the key events of an identity: the current external identity, the commitment to the next owner key and the number of rotations.
- **Internal identity**: the secret keys of one key event, which only the device holds: the signing key of the owner, the nullifier key, the discovery secret key and the decryption key.
- **External identity**: the public keys of one key event, which a sender binds: the owner key, the nullifier key commitment, the discovery key and the encryption key. The hash of the owner key names the owner in a resource. Each key event publishes one external identity, and the wallet derives any number of unpublished ones for the intents of the user from the derivation secret of the key event (FR-025).
- **Derivation secret**: the secret of one key event from which the wallet derives the unpublished external identities of that key event. The recovery phrase gives it, and the wallet store holds it.
- **Recovery phrase**: the backup from which the wallet derives each key of each identity of the phrase. The wallet never stores it.
- **Wallet store**: the encrypted data on the device: the internal identity and the derivation secret of each key event of each identity, current and earlier, and the resources that the wallet knows.
- **Move**: an unbalanced transaction that consumes resources of an earlier key and creates the same quantities, less a fee, for the current external identity. A solver takes the fee and submits the move.
- **Issuer identity**: an identity that commits to no next key. Its owner key gives the kind of its tokens.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the acceptance test, a new wallet restores from the recovery phrase alone an identity that rotated three times, and it spends each token that each of the four owner keys held.
- **SC-002**: With a full copy of the wallet store and no recovery phrase, each attempt to rotate or to set another external identity fails, and the copy gives no key of a later key event.
- **SC-003**: In the acceptance test with eight open intents over different tokens of one identity and one transfer, each settles in any order that the solver chooses, and no action fails because of another action of the same identity.
- **SC-004**: After a rotation for a theft and the settlement of its moves, no resource that the identity held at the rotation can be spent with an earlier internal identity. The report of the wallet lists each resource that someone else spent first.
- **SC-005**: After a rotation is public, each new transfer to the identifier binds the new external identity.
- **SC-006**: All tokens of an issuer, over the whole life of the issuer, have one kind.
- **SC-007**: No public data links a move to its identity by transaction or by sender.
- **SC-008**: The time from the start of a rotation to the settlement of its moves is measured on the reference device for 1, 8 and 32 tokens, and the plan reports it.
- **SC-009**: The proof system and the verifier contract are the same before and after this feature.
- **SC-010**: A sender resolves each identifier to its current external identity with only an RPC of the home chain that the sender chooses, and with no other service.
- **SC-011**: After a planned rotation, each intent that was open stays open, and a solver can still fill it.
- **SC-012**: A solver that knows each published external identity cannot link any intent of the acceptance tests to the identifier of its creator.
- **SC-013**: In the acceptance test, an identity with no funds and no transaction on chain receives tokens, and its wallet shows them.
- **SC-014**: In the acceptance test with a home chain and a separate settlement chain, a sender on the settlement chain sends tokens to one identifier before and after a rotation on the home chain. Each resource binds the external identity that is current on the home chain, and the settlement chain has no account and no contract of the identity.

## Threat Model

Adversaries and what they control:

- A thief with a copy of the wallet store: the current and earlier internal identities and derivation secrets of each identity in it.
- A thief with the recovery phrase: each key of each identity of the phrase, current and future.
- A thief with the key of an issuer.
- A provider that answers lookups and gives chain data, on the home chain or on the settlement chain: it sees which identifiers a user looks up, and it can hold back or delay data.
- An observer of the chain: it sees each public key event and each transaction, with its time and its sender.
- A malicious sender: it binds any keys that it chooses.
- A party that submits a key event: it can delay the key event or not submit it, but it cannot change it.

Guarantees:

- A copy of the wallet store does not allow a rotation, and it gives neither the recovery phrase nor a key of a later key event.
- After a rotation and the settlement of its moves, the earlier keys can spend no resource that the wallet moved.
- A provider cannot make the wallet accept a key state that does not belong to the identifier.
- No public data links a move to its identity by transaction or by sender.
- No public data links two identities of one recovery phrase.
- A copy of the wallet store cannot set the external identity, so senders never bind keys that a thief chose.
- No public data links an intent to the identifier of its creator.

Accepted risks:

- Until a move settles, the thief of the wallet store can spend the resources under each stolen key, so the move races the thief. This includes the late resources of earlier key events, because the wallet store keeps the earlier internal identities.
- The thief of the wallet store can derive the unpublished external identities of each stolen key event, and so link the intents of these key events to the identity. A rotation stops this for later intents.
- The thief of the wallet store can read the resources that the stolen keys decrypt, find resources that senders still send to the earlier external identity, and see when the user consumes a resource whose nullifier the stolen key opens.
- The time of a move can show that it follows a rotation.
- A thief who spends a stolen resource can offer a higher fee than the move of that resource.
- After a planned rotation, the earlier internal identity can spend the resources of open intents until the intents close.
- Each rotation is a public transaction on the home chain, so anyone sees when an identity rotates. The address that pays its gas is public too, so a payment from an address of the user links that address to the identity.
- Each rotation pays the gas of the home chain, also for an identity that uses only another settlement chain. The censorship resistance of the home chain sets how fast a rotation after a theft can settle.
- A provider that holds back the latest rotation can cause a sender to bind an earlier external identity.
- Each RPC and each intent pool that the user chooses sees the network address and the time of the requests that it gets.
- A stolen issuer key allows unlimited minting, and no rotation stops it.

Non-goals:

- Recovery after a theft of the recovery phrase.
- Network privacy of lookups and of submissions. The network layer is a later feature.
- Hardware keys or passkeys as owner keys.
- Delegation of signing (signsFor), for example to a hardware key, and delegation of reading (readsFor), for example with a viewing key.
- Threshold composition of several owner keys.
- A contract on a chain other than the home chain that reads the key state, and the bridge that it would need.
- Resources that move from one chain to another.

## Assumptions

- The users of this feature are developers and early users who run the stack. They use the command-line wallet or build on the library. A wallet for end users with a graphical interface is out of scope, and it can use the library.
- An identity has one owner key at a time. Threshold composition of several keys needs a change of the token logic, which checks one key.
- The wallet finds the resources that it receives through the existing discovery payload. Sync at scale, the choice of provider and notifications are a later feature.
- The token logic binds the hash of the owner key in the value ref and the hash of the issuer key in the label ref. The terms of an intent bind an unpublished external identity of the key event that is current when the user creates the intent (FR-025).
- A solver that is not linked to the identity submits the moves for their fees. A solver can also take as its fee the surplus that intents leave, as in the intent example of the integration tests.
- Any party pays the gas of a key event that it submits, for example the user from any funded address, or a relayer. How the user pays a relayer is outside this feature.
- A restore checks the identities of a recovery phrase in order, and it stops after a run of identities that have no key event on chain and received no resource, because an identity can receive before its inception key event is on chain. It checks the unpublished external identities of each identity in order, and it stops after a run of ones that received no resource, because an intent can stay unfilled. The plan sets the length of each run.
- The signsFor and readsFor relations and hardware keys are later features.
- The home chain of a production deployment is Ethereum mainnet. A test deployment uses a test chain as its home chain, for example Sepolia or anvil, and the identifier string names it.
- A wallet store works with the home chain and one settlement chain, which can be the home chain. A wallet store for more than one chain is a later feature.

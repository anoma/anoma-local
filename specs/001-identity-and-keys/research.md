# Research: Identity and Keys

**Feature**: [spec.md](spec.md)

Each decision states its rationale, its costs and the options that were rejected, as the Governance section of the constitution requires. D1 came from the spec; `/speckit-plan` added D2 to D13. D14 records the home chain that the user chose on 2026-11-30. D15 came from the analysis of the tasks. The tasks add D16.

## D1: The external identity has four keys

**Decision**: The external identity has four values: the owner key on P-256, the nullifier key commitment, the discovery key on Grumpkin and the encryption key on Grumpkin. The wallet derives all of them from the recovery phrase, and each key event replaces all four at once (FR-010).

**Rationale**:

- Each value has one role, and each role needs a property that a shared key breaks:
  - The token logic checks a P-256 signature of the owner (`circuits/crates/token_logic/src/public_key.nr`). The discovery key and the encryption key are on Grumpkin, so that a BN254 circuit can compute the encryption. No key is on both curves.
  - The nullifier key commitment is the hash of a secret (`circuits/crates/arm/src/resource.nr`). No public key gives it.
  - A discovery key apart from the encryption key lets a provider detect the resources of a wallet without reading them. A later feature on discovery specifies this delegation.
- The design needs no change to the circuits, the resource format or the verifier (FR-023).

**Costs**:

- A sender binds four values. The wallet hides this from the user: the identifier resolves to one external identity.
- Each unlinkable external identity, for example one for each intent, needs its own keys, and each one adds to the scan of the discovery blobs.
- The token logic checks the owner with ECDSA on P-256 and SHA-256 inside a BN254 circuit. Its cost against a check that is native to BN254 is not measured.

**Alternatives considered**:

- **One public key, as in Zcash Sapling** ([Zcash protocol specification](https://zips.z.cash/protocol/protocol.pdf), Sapling key components). Rejected for this feature, and a candidate for a later protocol spec.
  - Design, with `H` as Poseidon2 with a domain tag and `·G` as scalar multiplication on Grumpkin:

    ```text
    # internal identity, from the recovery phrase
    ask            : Grumpkin scalar     ak = ask · G             # spend key
    nullifier_key  : field element
    ivk            = H(IVK, ak, nullifier_key) as a scalar        # incoming viewing key
    d              : any diversifier     G_d = hash_to_curve(d)
    pk_d           = ivk · G_d

    external_identity = (d, pk_d)        # one value; each d gives an unlinkable one

    # sender
    resource.value_ref = H(OWNER, d, pk_d)
    esk random;  epk = esk · G_d;  key = H(SHARED, esk · pk_d)
    app_data.resource_payload = [epk, Enc(key, resource.fields)]   # no discovery blob

    # receiver: one key opens the payloads of every d
    for each payload: key = H(SHARED, ivk · epk); try Dec(key, payload)

    # compliance circuit: the owner relation replaces the check of the nullifier key commitment
    ivk = H(IVK, ask · G, nullifier_key)
    assert H(OWNER, d, ivk · hash_to_curve(d)) == resource.value_ref
    nullifier = H(NULLIFIER, nullifier_key, nonce, psi, commitment)

    # token logic: knowledge of ask, proved on the device (constitution IV), authorizes the spend
    ```

  - Gains:
    - A sender binds one value.
    - One incoming viewing key gives any number of unlinkable external identities, one for each diversifier, with no extra scan. This gives each intent its own external identity.
    - The check of the spend is native to BN254. Its gain is not measured.
    - The owner key is apart from the key of the account on chain, so the public account key never names an owner.
  - Rejected because:
    - It changes the compliance circuit and the meaning of the nullifier key commitment field. This is a protocol change: new circuit keys, a new Groth16 setup and a new verifier deployment, with a spec of its own (constitution, Governance).
    - The incoming viewing key reads all resources, so a delegation of detection needs one more key.
- **The Sapling design with a nullifier key for each resource**: the sender derives `nullifier_key = H(NK, esk · pk_d)` and binds its commitment, so that only the token logic changes. Rejected: the sender can compute the nullifier, so it learns when the receiver spends.
- **All keys derived from one public parent key**: with a public derivation, a holder of one child secret key and of the public parent computes the parent secret key, as with the non-hardened keys of [BIP-32](https://github.com/bitcoin/bips/blob/master/bip-0032.mediawiki). A provider with the discovery secret key then gets each secret key. Rejected.
- **One key for discovery and encryption**: saves one key and one blob for each resource. Rejected: no delegation of detection, and each wallet must try to decrypt each full payload.
- **One key for the owner and for encryption, on one curve**: rejected. One key that signs and encrypts goes against key separation, and encryption on P-256 is expensive in a BN254 circuit.

## D2: The P256Account is the key event log, and the wallet does not use keriox

**Decision**: The `P256Account` of an identity is its key event log. Its key state is the latest key event, and only the committed next owner key can add a key event. The wallet does not depend on keriox or keri-sdk.

**Rationale**:

- The clarification of 2026-11-26 puts the key events on chain only, and any Ethereum RPC resolves an identifier (FR-006). D14 puts them on one home chain, Ethereum. The chain orders the key events, so the wallet needs no witnesses and no check for conflicting key event logs.
- The account already has what KERI gives here: a self-certifying address, which the factory computes with CREATE2 from the inception (`contracts/src/P256AccountFactory.sol`), and pre-rotation, as the account commits to the digest of its next key (`contracts/src/P256Account.sol`).
- A token binds a plain key, not a KERI identifier (`CONTEXT.md`, Signer), so no circuit needs KERI data.
- One mechanism for one concern (constitution VII). A second key event log in keriox would hold the key state in a second place, which must follow the first.

**Costs**:

- Each rotation costs gas and is public on chain (spec, Threat Model).
- The key events are on one EVM chain, the home chain (D14), and KERI tools cannot read them.

**Alternatives considered**:

- **A keriox key event log with witnesses**: rejected. It needs a network of witnesses that the stack must run (constitution I), and the clarification of 2026-11-26 rejected a separate network.
- **A keriox log anchored on chain**: rejected. Two mechanisms for one concern (constitution VII), and the wallet must check that they agree.

## D3: The identifier is the address of the account, and the inception can stay off chain

**Decision**: The identifier is the CREATE2 address of the account. The salt is `keccak256(abi.encode(externalIdentity, nextKeyDigest))` of the inception key event, so the address commits to the whole inception. Until the first rotation, the identifier string carries the inception, and a sender checks it against the address. At the first rotation, the party that submits it creates the account with the inception, then calls `rotate` (FR-026). A key event on chain takes precedence over the inception in the string (FR-006).

**Rationale**:

- An ERC-4337 account has a counterfactual address before its creation, and it can receive funds at it ([ERC-4337, First-time account creation](https://eips.ethereum.org/EIPS/eip-4337#first-time-smart-contract-account-creation)). So an identity receives with no funds and no transaction (FR-026, SC-013).
- The address certifies the inception with no trusted party (FR-003). Today the salt binds only the owner key and the next key digest (`P256AccountFactory._salt`), so it must grow to the whole external identity (FR-024).
- `createAccount` returns the existing account if the address has code, so a creation by any party is safe and idempotent.
- The factory deploys the implementation in its constructor, so the same address exists on each chain where the factory has the same address. Only the home chain holds the key events, so the identifier string names the home chain with its CAIP-2 ID (D14).

**Costs**:

- Until the first rotation, the identifier string is long: the base64url encoding of 256 bytes of inception (contracts/formats.md).
- The inception shows the whole first external identity. It is public by design: senders bind it.

**Alternatives considered**:

- **The inception on chain at creation**: rejected by the clarification of 2026-11-26. The user would need funds before the first receipt.
- **A short identifier and the inception on a server**: rejected. The server is a party that the user must trust or run (constitution I), and SC-010 allows only an RPC of the home chain.

## D4: The key state is the whole external identity, and the rotation message covers it

**Decision**: The key state of the account holds the whole external identity: the P-256 owner key, the nullifier key commitment, and the Grumpkin discovery key and encryption key, with the next key digest and the sequence number. `rotate` takes a new external identity, and the new owner key signs an EIP-712 struct of the whole key event (contracts/account.md). The account checks only that the owner key is a P-256 point; the reader checks the other fields.

**Rationale**:

- FR-024: only a key event sets the external identity. If the current owner key could set the Grumpkin keys, a thief of the wallet store could make senders encrypt to the thief.
- FR-027: any party submits a rotation. The signature of the next owner key covers each field, so the submitter cannot change one. Today the signature covers only the next key digest (`P256Account.rotate`).
- The `KeyStateSet` events carry each signed key event, so a reader checks the whole chain of key events from the inception, and a provider cannot fake a key state (spec, Threat Model). One `eth_getLogs` with the account address gives the events (SC-010).
- The check of the P-256 key stays in the account, because the account verifies signatures with it. A wrong Grumpkin key harms only the identity that set it, and the reader rejects it, so the account does not check it (constitution VII).
- Reorgs: a sender reads the latest block. If a reorg removes a rotation, the keys that senders bound still belong to the user, and the wallet submits the same signed key event again. The moves do not depend on the rotation (D8).

**Costs**:

- Each rotation logs its signature as event data, and each lookup is a log query, not one `eth_call`.
- The key state takes more storage slots, so `createAccount` and `rotate` cost more gas. The plan measures both with a forge gas snapshot. The signature check of a rotation uses the P256VERIFY precompile, at 6900 gas under [EIP-7951](https://eips.ethereum.org/EIPS/eip-7951).
- The change of the account is a change of tested behaviour, so the spec names it (Changes to Existing Behaviour). No account is deployed and the account is not on `main`, so the change needs no migration (constitution XI).

**Alternatives considered**:

- **Trust `getKeyState`**: rejected. The provider can return any key state, and the reader cannot detect it.
- **Only the owner key, the next key digest and the sequence number in storage, and the rest in the event**: deferred. Readers read the events anyway, so this saves storage gas. The plan keeps the storage as it is and measures the gas first (D13).
- **A second contract that holds the Grumpkin keys**: rejected. The key state would be in two places (constitution VII).
- **The current owner key signs a change of the other keys**: rejected by FR-024.

## D5: The derivation layout

**Decision**:

- The recovery phrase is a BIP-39 mnemonic of 24 English words, with the empty passphrase. The crate is `bip39` 2.2.2 with its `zeroize` feature; `Cargo.lock` already has this version through `nostr`.
- SLIP-0010 on NIST P-256 derives each node, with each step hardened, at `m / PURPOSE' / identity' / role' / index'` (data-model, Derivation layout). The crate is `bip0032` 0.2.2.
- The owner key and the issuer key are the P-256 node keys. The nullifier key, the discovery secret key and the decryption key are `HMAC-SHA512(domain tag, node key)`, read as a 512-bit integer and reduced modulo the order of their field.
- The owner key of key event `n` is at `index` `n`, so the next owner key comes only from the phrase (FR-004, FR-011).

**Rationale**:

- One backup restores each key of each identity, also the earlier keys that a move needs (FR-001, FR-016).
- Each step is hardened, so a leaked child key does not give its parent or its siblings. With a non-hardened step, a child private key and the parent public key give the parent private key ([BIP-32, Security](https://github.com/bitcoin/bips/blob/master/bip-0032.mediawiki#security)). A thief of the wallet store therefore gets no key of a later key event (SC-002).
- P-256 is the one signing curve: the token logic checks P-256 (`circuits/crates/token_logic`), the account verifies P-256, and the secure hardware of phones and WebCrypto keys that cannot be exported use P-256.
- SLIP-0010 defines the derivation for NIST P-256, with the curve string `Nist256p1 seed` and test vectors ([SLIP-0010](https://github.com/satoshilabs/slips/blob/master/slip-0010.md#master-key-generation)).
- `bip0032` depends on `p256` 0.14, the version of the workspace, zeroizes its keys, and tests the four NIST P-256 vectors of SLIP-0010 ([its NIST P-256 tests](https://github.com/koushiro/rust-bips/blob/master/bip0032/tests/slip10/nist256p1.rs)).
- The reduction uses only HMAC-SHA512, the primitive of SLIP-0010, from a reviewed library. A uniform 512-bit integer reduced modulo a prime `p` below 2^256 has a bias of at most `p / 2^512 < 2^-256`. RFC 9380 asks for at most 2^-k with k = 128 ([RFC 9380, Section 5](https://www.rfc-editor.org/rfc/rfc9380.html#section-5)).
- The issuer key has its own role, so an owner phrase never gives an issuer key, also if the user uses one phrase for both by mistake (FR-018).

**Costs**:

- `cast` and BIP-32 wallets cannot derive these keys.
- `bip0032` has few users: 18,197 downloads ([crates.io](https://crates.io/crates/bip0032)). The wallet runs the SLIP-0010 vectors in its own tests, and the independent review that constitution X asks for covers the crate.
- The layout and the reduction are a new construction. This decision is its written rationale, and it needs the independent review before a production deployment (constitution X).
- `PURPOSE` is not registered anywhere. The P-256 master node differs from the secp256k1 master node of BIP-32 wallets, because SLIP-0010 uses another curve string, so a clash needs another P-256 wallet with the same purpose.

**Alternatives considered**:

- **BIP-32 on secp256k1**: rejected. It adds a second signing curve, and phone hardware and WebCrypto do not sign with it.
- **Random keys, with a new backup at each rotation**: rejected. The user would need a new backup after each rotation.
- **A BIP-39 passphrase**: rejected. It is a second secret to back up (FR-001 shows one phrase).
- **A hot seed for the keys in the store and the phrase only for the owner keys**: rejected. The store holds the internal identities anyway, so the second secret protects nothing and doubles the backups.
- **RFC 9380 hash to field with `DefaultFieldHasher` of `ark-ff`**: rejected. For fields of 254 to 256 bits it pads with the output length and not with the block size of the hash, so it does not follow RFC 9380 ([arkworks issue 849](https://github.com/arkworks-rs/algebra/issues/849)).
- **An own `expand_message_xmd`**: rejected. It adds own cryptographic code and gives nothing that the HMAC reduction does not give.
- **`hd-wallet` for SLIP-0010**: rejected. It uses `p256` 0.13 through `generic-ec`, a second version in the workspace, and its tests leave out the second NIST P-256 vector ([its tests](https://github.com/LFDT-Lockness/hd-wallet/blob/main/tests/slip10_test_vector.rs)).

## D6: A derivation secret for each key event gives the unpublished external identities

**Decision**: The derivation secret of key event `n` is the node key and the chain code of `m / PURPOSE' / identity' / 4' / n'`. The unpublished external identity `j` has its keys at `D / j' / role'`, with the rules of D5. The wallet takes the next `j` for each new intent. The store keeps the derivation secret of each key event, and a rotation gives a new one (FR-010, FR-025).

**Rationale**:

- A hardened SLIP-0010 child needs only the node key and the chain code of its parent, so the wallet derives new unpublished external identities with no recovery phrase.
- All four keys of an intent are new: the terms carry the hash of the owner key and the nullifier key commitment, and the payload carries the discovery key and the encryption key. A shared key would let a solver link the intent to the published external identity (US2, scenario 4; SC-012).
- A restore derives the same identities from the phrase and finds their resources (FR-025).

**Costs**:

- Each unpublished external identity adds a discovery key that the wallet tries on each discovery blob, so the scan time grows with the number of intents (D1). The plan measures the scan time against the number of keys on the reference device (D13).
- A thief of the store derives the unpublished external identities of each stolen key event (spec, accepted risks).
- Two wallets of the same identity can take the same `j` for two intents. A solver can then link those two intents to each other, but not to the identifier.
- `bip0032` makes no node from a stored node key and chain code. So the wallet has its own hardened SLIP-0010 step for the children of a derivation secret, with the retry of SLIP-0010 for an invalid key. Tests compare it with the SLIP-0010 test vectors and with `bip0032`.

**Alternatives considered**:

- **Diversified addresses as in Zcash Sapling**: rejected in D1, as a protocol change.
- **Random keys for each intent, only in the store**: rejected. A restore could not find their resources (FR-025).
- **One unpublished external identity for all intents of a key event**: rejected. A solver links the intents to each other.

## D7: A restore stops after 20 unused indexes

**Decision**: A restore checks the identities of a phrase in order, and stops after 20 in a row with no account and no resource. For each key event, it checks the unpublished external identities in order, and stops after 20 in a row with no resource.

**Rationale**:

- BIP-44 sets the gap limit of addresses to 20 ([BIP-44, Account discovery](https://github.com/bitcoin/bips/blob/master/bip-0044.mediawiki#account-discovery)). An unpublished external identity is like an address: an intent can stay unfilled.
- BIP-44 stops the account discovery at the first account with no transaction. Here, an identity can be in use with no key event on chain and with no transaction of its own (FR-026), so the wallet uses the gap of 20 for identities too.
- `create_identity` takes the next free index, so a gap comes only from identities that the user never used.

**Costs**: The restore tries up to 20 more identities, each with up to 21 key sets for each key event. The plan measures the restore time (D13).

**Alternatives considered**:

- **The BIP-44 rule for accounts**: rejected. It loses an identity that came after an identity with no history.
- **A list of the identities on chain**: rejected. It links the identities of one phrase (FR-005).

## D8: Moves and transfers are partial transactions that leave a fee

Spec 002 owns this decision now ([002 research.md](../002-intent-infrastructure/research.md), D1).

**Decision**: Each transaction of the wallet, a move, a transfer or a mint, is a partial transaction whose leaf proofs the device makes. It leaves a fee in one kind, and it carries a fee payload for the solver that the user chooses (contracts/formats.md). The solver checks that the delta of the actions is the fee plus the rcv sum, takes the fee with its surplus action, and submits the transaction. By default, the wallet makes one move for each resource of an earlier key; the user can join resources in one move, for example to leave the fee in another token.

**Rationale**:

- FR-013: no account of the identity sends a move, and the solver gets the fee. The user needs no ETH (US3, scenario 9).
- The matcher needs no change. A fee payload is an order that gives the fee of a kind and wants zero of the same kind, which the constraint of each kind accepts, and the solver already creates the surplus for itself (`crates/solver/src/cp_sat.rs`, `Solver::take_surplus`).
- The solver learns the fee, but not the receiver, because the wallet creates the new resources itself. A move as an intent would show the receiver to the solver in the payload.
- One action consumes a resource and creates its new resource. A move as an intent needs one more action for each intent.
- A repeated nullifier makes the contract revert the whole transaction (`crates/solver/src/lib.rs`, `has_fresh_nullifiers`). One move for each resource therefore fails alone if a thief spends that resource first (spec, Edge Cases).
- One mechanism for moves, transfers and mints (constitution VII). The solver makes the step, root and wrap proofs, whose inputs are proofs (constitution IV).

**Costs**:

- The solver and the intent crate get the fee payload, a second kind of payload next to the intent payload.
- Each move of one resource pays its own fee.
- A solver that composes many moves loses its gas if a thief spends one resource first, so it should check the nullifiers on chain before it submits.

**Alternatives considered**:

- **A move as an intent for each kind**: rejected. The solver learns the receiver, each resource needs two actions, and a move cannot leave its fee in another kind.
- **The user submits from a funded address**: rejected as the default. It links that address to the moves (SC-007), and the device would make the Groth16 wrap, whose setup takes about 8 GB of memory (`README.md`, Checks).
- **An ERC-4337 paymaster**: rejected. The account of the identity would send the move (FR-013).

## D9: The chain reader on an Ethereum RPC reads every event

**Decision**: `RpcChainReader` reads the `ActionExecuted`, `DiscoveryPayload` and `ResourcePayload` events of the AnomaVerifier on the settlement chain, with `eth_getLogs`, in block ranges, from the deployment block. The wallet keeps the commitment tree and the nullifiers that it saw in the store, and it makes its membership paths with `anoma_arm::belt::Belt`. It never asks the provider for one path or one nullifier.

**Rationale**:

- Constitution III: a provider learns only what the user gives it. A query for one nullifier or one path tells the provider which resources the user owns.
- Any Ethereum RPC answers `eth_getLogs` (constitution, The Stack).
- Sync at scale is a later feature (spec, Assumptions). The `ChainReader` interface lets it add an implementation (contracts/interfaces.md).
- The cursor holds the hash of its block, so the reader detects a reorg.

**Costs**: The wallet reads every commitment and nullifier, and the time of the first scan grows with the history of the chain (Complexity Tracking in plan.md). After a reorg, the wallet reads again from the deployment block, because it keeps no checkpoint of final blocks. The feature on sync can add checkpoints.

**Alternatives considered**:

- **`isNullifierContained` and the paths from the provider**: rejected. The provider learns the resources of the user.
- **The Envio indexer of `indexer/`**: deferred to the feature on sync. The user must run it or trust its operator, and the wallet must still hide which resources it asks about.

## D10: The wallet store is SQLite with SQLCipher and a key from Argon2id

**Decision**: The store is one SQLite file in WAL mode, with `rusqlite` 0.43.0 and its feature `bundled-sqlcipher-vendored-openssl`. The SQLCipher key is the raw 32-byte output of Argon2id over the store secret. The parameters are the second recommended option of RFC 9106: 3 passes, 4 lanes and 64 MiB. A header file next to the database holds the parameters and the salt (contracts/formats.md). The command-line wallet asks for the store secret at each command, or reads it from a file that an option names.

**Rationale**:

- SQLite gives atomic writes of many records, and WAL mode lets a reader and a writer work at the same time.
- SQLCipher encrypts each page with AES-256-CBC and checks it with HMAC-SHA512 ([SQLCipher design](https://www.zetetic.net/sqlcipher/design/)). So the file shows no key and no resource.
- A raw key in `PRAGMA key` skips the PBKDF2 of SQLCipher ([SQLCipher API, PRAGMA key](https://www.zetetic.net/sqlcipher/sqlcipher-api/#PRAGMA_key)), so the memory-hard Argon2id derives the key.
- Signal uses SQLCipher on the desktop and on Android ([Signal Desktop package.json](https://github.com/signalapp/Signal-Desktop/blob/main/package.json), [Signal Android versions](https://github.com/signalapp/Signal-Android/blob/main/gradle/libs.versions.toml)).
- RFC 9106 gives the second option for less memory ([RFC 9106, Section 4](https://www.rfc-editor.org/rfc/rfc9106.html#section-4)). The wallet has no daemon and derives the key at each command, so the first option, with 2 GiB, would run at each command. The header holds the parameters, so a later version can raise them.
- The vendored OpenSSL gives the same build on macOS and Linux (constitution, Governance: pinned tool versions).
- This settles the open question of the clarify run: the user gives the store secret at each command.

**Costs**:

- The build compiles SQLCipher and OpenSSL from C sources.
- SQLCipher uses AES-CBC with an HMAC, not an AEAD mode.
- The user enters the store secret at each command.

**Alternatives considered**:

- **Plain SQLite with encrypted columns**: rejected. The indexes and the other columns stay in clear.
- **One encrypted file, written again at each change**: rejected. No atomic change of one record, and each change writes the whole file.
- **The key chain of the operating system**: deferred. It differs on each platform, and a later wallet for end users can add it behind `WalletStore`.
- **The PBKDF2 of SQLCipher**: rejected. It is not memory-hard.

## D11: Versions of the formats

**Decision**: The account has `VERSION() = "2.0.0"`. The identifier string starts with `anoma:1`. The signed key event, the fee payload, the store header and the deployment file have the version 1. The database schema has `PRAGMA user_version`. The derivation layout has `PURPOSE`. Known-answer tests fix the keys that one phrase gives for each role and for each key event.

**Rationale**: FR-022 and constitution XI. The known-answer tests make FR-017 testable: a later wallet must derive the same keys from the same phrase.

**Costs**: A new derivation layout needs a new purpose, and the wallet keeps the derivation of each earlier purpose.

**Alternatives considered**: **No version on the derivation**: rejected, as FR-017 could not be tested.

## D12: Names

**Decision**:

- In `CONTEXT.md`, the **address** of a receiver becomes its **external identity**, and the glossary gets the terms of the Key Entities of the spec and the fee payload.
- In code, `GrumpkinAddress` becomes `GrumpkinPublicKeys`, the trait `ReceiverAddress` becomes `DiscoveryPublicKeys`, `Discovery::Address` becomes `Discovery::PublicKeys`, and `Discovery::address` becomes `public_keys`. The field `receiver` of the intent payload keeps its name.
- The `P256Account` keeps its name.

**Rationale**: Constitution VIII: one thing has one name. The Grumpkin keys are a part of the external identity, not the whole, so they get the plain name of what they are.

**Costs**: The rename touches `crates/discovery`, `crates/intent`, `crates/solver` and `crates/integration-test`, and the README.

**Alternatives considered**:

- **`GrumpkinExternalIdentity`**: rejected. It has no owner key and no nullifier key commitment.
- **`IdentityAccount` for the account**: rejected. The rename changes the bindings and the tests for no gain; the name still says what the account checks.

## D13: Measurements

**Decision**: The reference device is the Apple M5 Pro with 64 GB of memory that runs `just crates-prove-times`. A new benchmark `rotation_times` in `crates/integration-test` measures, for 1, 8 and 32 tokens, the time from the start of a rotation to the settlement of its moves on anvil (SC-008). The same benchmark measures the scan time against the number of discovery keys and the restore time of an identity that rotated three times. A forge gas snapshot measures `createAccount` and `rotate`.

**Rationale**: SC-008, and the costs of D4, D6 and D7. The constitution asks that each number cites a measurement.

**Costs**: The benchmark proves and wraps transactions, so it runs behind `slow-tests`, as `prove_times` does.

**Alternatives considered**: **Estimates from the proof times of `prove_times`**: rejected. They leave out the scan, the composition by the solver and the settlement.

## D14: Ethereum is the home chain of each identity

**Decision**: The key events of each identity are on one home chain: Ethereum mainnet in production, and a test chain in a test deployment. The factory and the accounts are deployed only on the home chain. The identifier string names the home chain with its CAIP-2 ID, for example `eip155:1` (contracts/formats.md). The wallet resolves identifiers and submits key events on the home chain, and it reads and sends transactions on the settlement chain, which can be the home chain. No contract on another chain reads the key state.

**Rationale**:

- The decision of 2026-11-30: one identity is the same on each chain (FR-028).
- Only wallets read the key state. A sender binds plain keys in a resource, the token logic checks one key (`CONTEXT.md`, Signer), and the wallet sends no transaction from the account (FR-013). So the other chains need no copy of the key state and no bridge.
- One key event log: a rotation happens one time, and no chain can lag behind another (constitution VII).
- The inception in the identifier string stays valid on each chain, because its precedence rule (FR-006) needs only the home chain.
- Ethereum has no single sequencer that can delay a rotation after a theft. It has the P256VERIFY precompile that the account uses (D4, [EIP-7951](https://eips.ethereum.org/EIPS/eip-7951)).

**Costs**:

- Each rotation pays the gas of Ethereum, also for a user who uses only another settlement chain. The forge gas snapshot gives the gas (D13); its price depends on the base fee at that time.
- When the settlement chain is not the home chain, the wallet needs two RPCs: one of the home chain and one of that chain. The provider of the home chain learns which identifiers the user resolves (spec, Threat Model).
- A sender that cannot read the home chain cannot send, also when its own chain works.
- The rotation message has no chain ID (contracts/account.md), so anyone can create a copy of an account on another chain where the factory has the same address, and relay the key events to it. A reader ignores the copy, because the identifier string names the home chain.

**Alternatives considered**:

- **A copy of the key event log on each chain**: rejected. Each rotation pays gas on each chain. A chain that lags gives the keys of an earlier key event, also after a rotation for a theft. After the first rotation on one chain, the inception in the identifier string is out of date on each chain where the account has no code.
- **A home chain for each identity, which the identifier string names**: rejected for now. A sender would need an RPC of each home chain that a receiver chose. The format names the chain, so a later version can allow it (constitution XI).
- **An L2 as the home chain**: rejected. Its gas is lower, but its sequencer can delay a rotation, and each identity depends on the life of that L2.
- **keriox with witnesses as the source of truth**: rejected, as in D2. The stack would have to run a network of witnesses (constitution I).
- **A bridge or a light client that gives the key state to contracts on other chains**: not needed, because no contract reads the key state. A later feature can add it if a contract must read it.

## D15: Shared contract test suites behind a `testing` feature

**Decision**: The contract tests of `KeyStateReader`, `KeyEventSubmitter`, `ChainReader` and `WalletStore` are generic functions in `crates/wallet/src/testing.rs`, behind the feature `testing` of `anoma-wallet`. The unit tests of `anoma-wallet` run them for the memory implementations and for `SqlCipherStore`. `crates/integration-test` turns on the feature and runs them for the RPC implementations on anvil, behind `slow-tests`.

**Rationale**: Constitution VI: each implementation passes the same contract tests. The RPC implementations need anvil, which `crates/integration-test` starts, so the suites must be in a crate that both crates can use.

**Costs**: A public module that only tests use, behind a feature. A build without the feature does not compile it. The `cargo test` and `cargo clippy` recipes of `justfile` already use `--all-features`, so the check command compiles it.

**Alternatives considered**:

- **A copy of each suite in each crate**: rejected. The copies drift, and then the implementations no longer pass the same tests.
- **A separate crate `anoma-wallet-testing`**: rejected. It adds a crate for one module.
- **All contract tests in `crates/integration-test`**: rejected. The memory implementations and `SqlCipherStore` would then need `slow-tests` and anvil for their unit tests.

## D16: `clap` and `rpassword` for the command-line wallet

**Decision**: The command `anoma-wallet` parses its arguments with `clap` 4.6.10 and its features `derive` and `env`. It reads the store secret and the recovery phrase from the terminal with `rpassword` 7.5.5, which turns off the echo. Both versions are the latest on crates.io on 2026-12-01 (`cargo search`).

**Rationale**:

- `clap` gives each global option of contracts/cli.md its environment variable (`env`), checks the options that need other options (`requires`), writes the help, and exits with the code 2 on a usage error, as contracts/cli.md states.
- `rpassword` does one thing: it reads a line from the terminal with no echo, on Unix, macOS and Windows ([crates.io](https://crates.io/crates/rpassword)). FR-021 needs this for each secret that does not come from a file.

**Costs**: `clap` with `derive` adds a procedural macro to the build of the command. The library does not depend on either crate.

**Alternatives considered**:

- **A smaller argument parser, such as `lexopt`**: rejected. The command would need its own code for the environment variables, the help and the exit codes.
- **`dialoguer` for the prompt**: rejected. It also has confirmation and selection prompts, which the wallet does not use; the user chose `rpassword` on 2026-12-01.
- **A prompt with the terminal settings of the operating system in the wallet code**: rejected. It needs code for each platform.

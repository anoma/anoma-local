# Contract: The wallet library

**Crate**: `anoma-wallet` | **Requirements**: FR-020 and each requirement named below

Applications do each operation of the feature through this library. The command-line wallet uses only this interface ([cli.md](cli.md)). The signatures are a sketch; the names and the errors are the contract.

```rust
pub struct Wallet<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> { /* … */ }

pub struct WalletParts<K, C, P> {
    pub key_states: K,
    pub chain: C,
    pub pool: P,
    pub prover: Arc<dyn CircuitProver + Send + Sync>,
    pub home: HomeDeployment,     // the home chain (D14): chain ID, factory and implementation addresses
    pub deployment: Deployment,   // the settlement chain: chain ID, verifier address, deployment block
    pub solver: GrumpkinPublicKeys,  // the solver that gets the fee payloads and the intent payloads
}
```

## Operations

| Operation | Result | Requirements |
| --- | --- | --- |
| `RecoveryPhrase::generate()` | A new phrase of 24 words. Its `Display` is the only way to show it. | FR-001 |
| `Wallet::create(store, parts)` / `Wallet::open(store, parts)` | A wallet on a new or an existing store. | FR-002 |
| `create_identity(&phrase)` | The identity with the next free index of the phrase, and its identifier string. Sends no transaction. | FR-001, FR-003, FR-005, FR-026 |
| `create_issuer(&phrase)` | An issuer identity of a new phrase, with no next key, and the warning text of FR-019. | FR-018, FR-019 |
| `identifier_string(identity)` | The identifier string, with the inception while the account has no code. | FR-003, FR-026 |
| `resolve(&identifier_string)` | The current external identity on the home chain, checked (formats, Identifier string). | FR-006, FR-007, FR-028 |
| `scan()` | Reads the chain, finds the new resources of each key event and of each unpublished external identity, marks the spent ones, settles or voids the intents and the transactions, and moves the late resources of earlier keys with the fee policy of their kind. Returns a report. | FR-014, FR-015 |
| `token_kind(&issuer)` | The kind of the tokens of an issuer identifier string: the logic ref of the token circuit and the hash of the current owner key of the issuer. | US1 |
| `balances(identity)` | The quantity of each kind, apart for each state of the resources (data-model), of one identity or, with `None`, of all identities. | US1 |
| `transfer(from, &to, kind, quantity, fee)` | Resolves `to`, proves the actions, and puts the partial transaction with its fee payload in the pool. The consumed resources are reserved until the transaction settles or fails. | FR-007, FR-008, FR-013 |
| `create_intent(from, offer, want, fee)` | Binds a new unpublished external identity of the current key event in the terms and the payload, and puts the intent in the pool. | FR-009, FR-025 |
| `cancel_intent(intent, fee)` | Sends a move of the offered resources; the intent is void when the move settles. | FR-012 |
| `rotate(identity, &phrase, reason)` | Derives the new key event, signs it, stores it, and returns the signed key event and the moves to send. | FR-010, FR-011, FR-012, FR-024, FR-027 |
| `send_with_fee(&spends, &outputs, fee)` | Proves one action on the device with the fee payload for the solver in its first created resource, and puts it in the pool. The transfers and the moves use it. | FR-013 |
| `submit_key_event(&signed, &submitter)` | Sends the signed key event through a `KeyEventSubmitter`. | FR-026, FR-027 |
| `send_moves(moves)` | Puts each move in the pool. | FR-012, FR-013 |
| `follow_rotation(identity, &phrase)` | Derives each key event on the home chain that the wallet did not make, checks that it is the key event on the home chain, keeps it, and moves the resources of the earlier keys. | FR-010, FR-014, FR-028 |
| `exposed_resources()` | The resources that an earlier key can still spend, and those that someone else spent first. | FR-015 |
| `set_fee_policy(kind, fee)` | The fee of a move of one resource of `kind`. | FR-013 |
| `restore(&phrase, kind)` | Restores each identity of an owner or an issuer phrase into an empty store (data-model, Restore). | FR-016, FR-017 |
| `mint(issuer, &to, quantity, fee)` | Mints tokens of the issuer's kind for `to`. | US5 |

## Errors

One `thiserror` enum, `anoma_wallet::Error`. No variant holds a secret, and its `Display` names the item that failed (FR-021). The main variants:

- `WrongPhrase`: the phrase does not derive the identity, or the next owner key of the rotation is not the committed one (FR-011).
- `NotResolvable`, `InceptionMismatch`, `InvalidKeyEvent { sequence_number }`, `InvalidKeyState`, `WrongHomeChain`: from the resolver.
- `InsufficientFunds { kind, needed, available }`. `TooManyResources { needed, max }`: the transfer needs more resources than one action takes. `NotOnChain { commitment }`: a resource to spend is not in the commitment tree of the wallet.
- `UnknownIdentity { identity }`: the wallet has no identity with the index.
- `NoFeePolicy { kind }`: a late resource of a kind with no fee policy; the scan reports it and moves nothing.
- `ForeignKeyEvent { sequence_number }`: a key event on the home chain that the phrase does not derive; someone else has the recovery phrase.
- `IssuerCannotRotate`.
- `WrongChain { role }`: the RPC of the home or the settlement chain has another chain ID than its deployment. `OtherDeployment { role }`: the parts of `Wallet::open` have another deployment than the store. `NoWallet` and `WalletExists`: the store has no wallet for `open`, or has one for `create`.
- `Surplus { kind, quantity }`: a partial transaction would leave more than its fee. `NoCreatedResource`: a partial transaction has no created resource to carry its fee payload.
- `Phrase`, `Derivation` and `InvalidIdentifierString`: a phrase, a derivation step or an identifier string that is not valid.
- `Store`, `Chain`, `KeyStates`, `Pool`, `Prover`, `Submitter`, `Discovery`: errors of the parts, with their source.

## Guarantees

- No operation stores, logs or returns the recovery phrase, except `RecoveryPhrase::generate`.
- `rotate` with a wrong phrase fails before it writes to the store.
- `rotate` derives the keys of key event `n + 1` only from the phrase; the store holds no key of a later key event (SC-002).
- Each partial transaction that the wallet sends has a fee payload, and the wallet never sends a transaction to the chain from an account of an identity (FR-013).
- Each intent binds an unpublished external identity that no other intent of the wallet binds (FR-025).

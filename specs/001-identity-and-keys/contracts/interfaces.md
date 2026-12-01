# Contract: Interfaces of the wallet

**Decisions**: D4, D9, D10, D14 in [research.md](../research.md)

`KeyStateReader` and `KeyEventSubmitter` use the home chain. `ChainReader` uses the settlement chain, which can be the home chain (D14).

The wallet uses each part below only through its trait (constitution VI). Each implementation passes the same contract tests: the tests take the trait as a generic parameter and run once for each implementation. The methods that wait for the network are async, as those of `IntentPool` are.

The wallet also uses the existing traits as they are: `CircuitProver` and `ResourceLogic` of `anoma-prover`, `Signer` of `anoma-token`, `Discovery` of `anoma-discovery` and `IntentPool` of `anoma-intent-pool`.

## KeyStateReader

Reads the key events of an identifier on the home chain.

```rust
pub trait KeyStateReader {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The key events of the account at `identifier` on the home chain, in order; empty if the account has no code.
    async fn key_events(&self, identifier: Identifier) -> Result<Vec<SignedKeyEvent>, Self::Error>;
}
```

- Implementations: `RpcKeyStateReader` (any RPC of the home chain: `eth_getLogs` of `KeyStateSet` with the account address, from the deployment block of the factory), `MemoryKeyStateReader` for unit tests.
- Errors: `WrongChain` if the chain ID of the RPC is not the home chain; transport errors. On an error, the resolver does not use the inception of the identifier string.
- Guarantee: it returns the key events as the chain has them. It does not check them; the resolver does (data-model, Key state).
- Contract tests: an address with no code gives no key event; a created account gives its inception; a rotated account gives each key event in order; a key event with a changed field fails the check of the resolver.

## KeyEventSubmitter

Puts a signed key event on chain, and pays its gas.

```rust
pub trait KeyEventSubmitter {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the account with the inception if it has no code, then makes the rotation.
    async fn submit(&self, key_event: &SignedKeyEvent) -> Result<KeyEventSubmission, Self::Error>;
}
```

- Implementations: `EthereumKeyEventSubmitter`, with an alloy provider of the home chain and the signer of any funded account on it (FR-027); `MemoryKeyEventSubmitter` for unit tests.
- Guarantee: it sends the key event as it is. It cannot change it, because the next owner key signed it.
- Errors: `NextKeyMismatch`, `InvalidRotationSignature` and `InvalidPublicKey`, decoded from the revert with the bindings; `AlreadyApplied` if the key state already has the sequence number; `WrongChain` if the chain ID of the provider is not the `homeChain` of the signed key event; transport and gas errors.
- Contract tests: a rotation of an account with no code creates the account and rotates it; a second submission of the same key event gives `AlreadyApplied`; a key event with a changed field fails with `InvalidRotationSignature`.

## ChainReader

Gives the events of the AnomaVerifier that the wallet needs to find its resources, to build membership paths and to see spent resources.

```rust
pub trait ChainReader {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The events after `cursor`, in chain order, and the cursor after them.
    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, Self::Error>;
}

pub struct ChainUpdate {
    /// Each executed action: its nullifiers and its commitments, in their order.
    pub actions: Vec<ExecutedAction>,
    /// Each emitted discovery or resource payload blob, with the tag of its resource.
    pub payloads: Vec<PayloadBlob>,
    pub cursor: ChainCursor,
}
```

- Implementations: `RpcChainReader` (`eth_getLogs` of `ActionExecuted`, `DiscoveryPayload` and `ResourcePayload` over block ranges, from the deployment block, on the settlement chain); `MemoryChainReader` for unit tests. A later feature on sync adds an implementation that does not need every event.
- Guarantees: the events come in chain order, with no gap and no repeat between two reads; the wallet keeps the commitment tree with `anoma_arm::belt::Belt` and asks no single path or nullifier, so the provider learns no resource of the user (constitution III).
- Reorgs: the cursor holds the hash of its block. If that block is no longer in the chain, `read` returns `Reorged`, and the wallet reads again from the last block that it saw as final.
- Contract tests: two reads with the cursor of the first give the events of one read; a reorg gives `Reorged`.

## WalletStore

Keeps the data of the wallet on the device (data-model, Wallet store).

```rust
pub trait WalletStore {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Runs `change` on the store, and keeps all of its writes or none.
    fn transaction<T>(&mut self, change: impl FnOnce(&mut Self::Tx<'_>) -> Result<T, Self::Error>)
        -> Result<T, Self::Error>;
    // Reads and writes of identities, key events, unpublished identities, resources, intents,
    // transactions, fee policies and the chain state, as data-model lists them.
}
```

- Implementations: `SqlCipherStore` (D10) and `MemoryStore` for unit tests.
- Guarantees: each `transaction` is atomic; the store never holds the recovery phrase (FR-002); `SqlCipherStore` refuses to open with a wrong store secret and reports `WrongSecret`, with no other detail; it migrates each earlier schema version.
- Contract tests: a write that fails in the middle leaves the store unchanged; the data that one open writes, the next open reads; a wrong secret gives `WrongSecret`; the file holds no key and no resource in clear (a test reads the raw bytes).

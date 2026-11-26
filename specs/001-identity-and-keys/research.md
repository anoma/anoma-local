# Research: Identity and Keys

**Feature**: [spec.md](spec.md)

Each decision states its rationale, its costs and the options that were rejected, as the Governance section of the constitution requires. `/speckit-plan` adds the other decisions of this feature to this file.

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

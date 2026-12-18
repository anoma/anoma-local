# Anoma local — glossary

The goal of Anoma local is to make general, privacy-preserving, intent-centric applications possible.

## Resources and actions

- **Resource**: an immutable record of eight fields: logic ref, label ref, value ref, quantity, nonce, nullifier key commitment, the ephemeral flag and a random seed. A transaction consumes resources and creates resources.
- **Persistent resource**: a resource whose commitment is in the commitment tree. Its owner consumes it with a membership path.
- **Ephemeral resource**: a resource that a transaction creates and consumes in the same transaction. Its consumption needs no membership path.
- **Commitment**: the hash of a created resource, which the contract adds to the commitment tree.
- **Nullifier**: the hash of a consumed resource and its nullifier key. The contract records it, so no one can consume the resource again.
- **Nullifier key**: the secret that opens the nullifier of a resource. The resource holds its commitment.
- **Logic ref**: the key hash of the logic circuit of a resource. A leaf proof of that circuit must exist for each resource of a transaction.
- **Public logic ref**: the logic ref that the chain sees: the logic ref of a resource with external calls, else zero. The forwarder of an external call checks the logic ref of the resource that carries the call, so that logic ref is public. The step circuit puts the public logic ref into the action digest, and the contract requires zero for each resource without external calls. So the chain and the indexers see only the logics that make forwarder calls, and the leaf proofs still use the real logic refs.
- **Label ref**: the hash of the label of a resource. The logic ref and the label ref together give the **kind**.
- **Kind base**: a Grumpkin point, one for each kind, with no known discrete logarithm.
- **Action**: one compliance unit: a list of 1 to 8 resources in any order, of which at least one is consumed. Each resource has its app data, and a consumed resource has the commitment tree root of its membership path. The contract makes the forwarder calls in the order of the list.
- **Created nonce**: the nonce of a created resource: the hash of its position among the created resources of its action and of the hash chain over the nullifiers of the action, in their order. The nullifiers are unique, so each nonce and each commitment is unique.
- **Action tree root**: the root of a Poseidon2 Merkle tree of depth 3 over the tags of an action, in their order, with padding leaves of zero after them. Each logic proof of the action takes it as a public input. A logic finds another resource of its action with a path to the tag of that resource.
- **Delta**: the Grumpkin point of an action: each consumed quantity times its kind base, minus each created quantity times its kind base, plus the rcv times the generator.
- **rcv**: the random scalar of an action that hides its quantities in the delta.

## Proofs

- **Leaf proof**: a ZK UltraHonk proof of a compliance circuit or of a resource logic. Each action has one compliance proof, and one logic proof for each resource in the order of the list.
- **Partial transaction**: a list of proved actions and the sum of their rcv values. Partial transactions compose by joining both lists and adding the sums.
- **Balanced**: a partial transaction whose sum of deltas is the generator times its sum of rcv values. Then the quantities of each kind balance.
- **Circuit variant**: the circuit for one size k of action, from 1 to 8: `compliance_k`, `first_step_k` and `next_step_k`. `just circuits-variants` writes them from the `compliance` and `step` libraries. Each step state carries the hash of the key hashes of all variants, and `root` checks it against its constant. So a larger maximum size needs new circuits, a new Groth16 setup and a new AnomaVerifier.
- **Step proof**: a non-ZK UltraHonk proof of a `first_step_k` or `next_step_k` circuit. It verifies the leaf proofs of one action of k resources and, for `next_step_k`, the previous step proof.
- **Root proof**: the proof of `root`. It verifies the last step proof and checks that the transaction is balanced.
- **Groth16 wrap**: the gnark circuit that verifies the root proof. Its Groth16 proof is the one proof that the contract checks.
- **Action digest**: the hash chain over the actions of a transaction. The step circuits compute it, and the contract computes it again from the transaction. The root proof binds it to the chain ID and the address of one AnomaVerifier, so that the proof verifies on that AnomaVerifier only.

## Commitment tree

- **Merkle Mountain Belt**: the commitment tree, a list of perfect binary trees under one Poseidon2 root. The contract and `crates/arm` take it from the `merkle-accumulators` packages for Solidity and Rust, and set its node hash and leaf check.
- **Membership path**: the hashes from a commitment to a root. The compliance circuit takes every path at the maximum length of 67 hashes, so the length does not show the age of the resource.
- **Historical root**: a root that the contract had at some time, from the root of the empty tree on. A membership path must lead to one. The action of an ephemeral resource shows a recent one, so that its root does not show that the resource is ephemeral.

## Tokens

- **Token**: a resource of the token logic. Its label ref is the hash of the P-256 public key of its **issuer**, so each issuer has its own kind. Its value ref is the hash of the P-256 public key of its **owner**.
- **Signer**: the P-256 key that signs the action tree root of an action that consumes a token of a quantity: the owner for a persistent token, and the issuer for an ephemeral token, whose consumption mints the quantity. A token of quantity 0 needs no signature. A token binds one key, not an identifier: after a rotation of its key, the owner moves its tokens to the new key.

## Identities

The terms internal identity, external identity and identity name come from the identity architecture of the [Anoma specifications](https://specs.anoma.net/latest/arch/system/identity/identity.html).

- **Identity**: a party that owns resources. It has one identifier and a sequence of key events. Each key event gives it an internal identity and an external identity.
- **Identifier**: the stable, self-certifying name of an identity, which senders use: the address of its `P256Account` on the home chain, which commits to the inception. Until the inception is on chain, the inception comes with the identifier, and a sender checks it against the address.
- **Key event**: a public record that sets the keys of an identity: first the **inception**, then each **rotation**. Each key event commits to the digest of the next owner key, so that only the next owner key can sign the next rotation.
- **Key state**: the result of the key events of an identity: the current external identity, the digest of the next owner key and the number of rotations.
- **Internal identity**: the secret keys of one key event, which only the device holds: the signing key of the owner, the nullifier key, the discovery secret key and the decryption key.
- **External identity**: the public keys of one key event, which a sender binds: the owner key, the nullifier key commitment, the discovery key and the encryption key. Each key event publishes one external identity, and the wallet derives any number of unpublished ones for the intents of the user from the derivation secret of the key event.
- **Derivation secret**: the secret of one key event from which the wallet derives the unpublished external identities of that key event.
- **Recovery phrase**: the backup from which the wallet derives each key of each identity of the phrase. The wallet never stores it.
- **Wallet store**: the encrypted data on the device: the internal identity and the derivation secret of each key event of each identity, and the resources that the wallet knows.
- **Move**: an unbalanced transaction that consumes resources of an earlier key and creates the same quantities, less a fee, for the current external identity. A solver takes the fee and submits the move.
- **Issuer identity**: an identity that commits to no next key, so its keys never change. Its owner key gives the kind of its tokens.
- **Home chain**: the one chain that holds the key events of each identity. Each settlement chain uses the identities of the home chain.
- **Settlement chain**: a chain where the AnomaVerifier settles the transactions of the stack. The home chain can also be a settlement chain.

## Intents and solvers

- **Intent**: an ephemeral resource whose label is the hash of its terms. Its creator gives up what the action consumes. The action that consumes the intent must create the resource of its terms.
- **Terms**: each field of the resource that the creator of an intent wants, except the nonce: the kind, the value ref, the quantity, the nullifier key commitment of the receiver and the random seed. The nonce comes from the compliance unit, so the receiver computes it from the nullifiers of the action that fills the intent. A fresh random seed for each intent keeps two intents from accepting the same resource.
- **Intent payload**: the data that a solver needs to fill an intent, with a tag and a version: the intent and its nullifier key, the terms, the offer, the explicit fee if the intent leaves one, the rcv sum and the discovery key and the encryption key of the receiver. The creator encrypts it to each chosen solver, in the app data of the intent.
- **Discovery**: how a receiver finds its resources. The creator encrypts payloads in the app data of a resource to the discovery key and the encryption key of the **external identity** of the receiver. The receiver finds its resources with its secret keys. In the Grumpkin scheme, the creator adds a discovery blob, an empty message for the discovery key, and the encrypted plaintext of the resource, and the receiver tries to decrypt every discovery blob. The plaintexts are field elements, and Grumpkin and Poseidon2 encrypt them, so a BN254 circuit can compute the encryption.
- **Intent pool**: a place where creators put submissions and solvers read them. The pool checks nothing, and it keeps each submission and each solver announcement for its pool lifetime. A solver finds the submissions whose payloads are for its keys or for the open keys, and checks the payload and the actions of a submission before it fills it.
- **Submission**: the proved actions of one intent or of one partial transaction that leaves a fee, with a version. The payloads for the solvers are in the app data of its created resources, so the proofs bind them. The SHA-256 hash of its bytes, the **blob hash**, identifies it across pools.
- **Pool lifetime**: how long a pool keeps a submission or a solver announcement. A submission stays fillable after it leaves a pool, until its resources are spent, and its creator can put it in a pool again.
- **Withdrawal token**: the secret that a pool gives the creator of a submission. Only its holder can ask the pool to drop the submission. Each submission has a new one, so two withdrawals of one creator share no key.
- **Open submission**: a submission whose payload the creator also encrypts to the open keys, so that each party can read and fill it with no key from the creator.
- **Open keys**: the discovery key and the encryption key whose secret keys are both 1, so both public keys are the generator of Grumpkin. They are constants, not the keys of a party.
- **Solver**: a party that finds submissions by discovery, chooses with a **matcher** the submissions that balance together, and proves the actions that fill the intents. It takes the surplus and the fees for its identity. The CP-SAT matcher chooses the most submissions.
- **Solver announcement**: the signed record of a solver in a pool: its identifier, its **payload keys** (the discovery key and the encryption key of the current key event of its identity), the logics and the kinds that it fills, its minimum fee for each type of submission and kind, and its gas address. The owner key of the solver identity and the gas address sign it.
- **Gas address**: the EVM address from which a solver sends transactions and pays their gas. Its key is not a key of the solver identity.
- **Surplus**: what is left of a kind after the solver fills the chosen intents. The solver creates it for itself from an ephemeral resource of quantity 0.
- **Fee payload**: the data that a solver needs to balance a partial transaction that leaves a fee, and to take the fee: the kind and the quantity of the fee and the rcv sum of the partial transaction. The wallet encrypts it to each solver that the user chooses, and to the open keys for an open submission, in the app data of the first created resource.

## Chain reads

- **Cursor**: the next block of the settlement chain that the wallet reads, and the hash of the block before it.
- **Reorg**: a change of the chain that replaces one or more blocks that the wallet read.
- **Checkpoint**: a block that the wallet read, and its hash. The wallet keeps one for each block after its final block in which it read an event of the AnomaVerifier, for the block before its cursor, and for its final block.
- **Final block**: the newest block that the wallet read at or before the finalized block that the RPC reports, with its hash. The chain does not replace it, and it never moves backward.
- **Rewind**: after a reorg, the removal of the chain events after the newest checkpoint that the chain still has, and the read again from the block after it.

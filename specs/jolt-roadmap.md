# Plan: All Proofs With Jolt

**Status**: Draft, 2026-12-18. This plan orders the specs. It is not a spec. Each step that changes the resource format, the public inputs or the verifier contract is a protocol change, and gets its own spec and a new deployment (constitution, Governance).

## Aim

- No proof and no check rests on BN254. The Ethereum Foundation says to treat BN254 as insecure, also against classical computers ([BN254 warning, 2026-12-06](https://blog.ethereum.org/2026/12/06/bn254-security-warning)).
- A proof that leaves the device of the user hides its witness against any later attacker, also one with a quantum computer. Leaf proofs go to intent pools and to solvers, so anyone can store them today and attack them later.
- Each proof is sound against a quantum computer, as far as the EVM allows.

Jolt is the zkVM of a16z crypto: it proves the run of a RISC-V program. Akita is its polynomial commitment on lattices, with soundness from the Module-SIS problem. Whiteout makes Akita proofs zero-knowledge, statistically: "no step uses a computational assumption" ([Whiteout paper](https://people.cs.georgetown.edu/jthaler/whiteout.pdf), §1.2). This plan uses Jolt with Akita and Whiteout. It does not use Jolt with Dory, because Dory and its zero-knowledge part BlindFold rest on BN254.

## The stack today and the target

| Part | Today | Target |
|---|---|---|
| Statement of a resource | Noir circuits, Poseidon2 over the BN254 scalar field | Rust guest programs, SHA-256 |
| Commitment tree | Merkle Mountain Belt with Poseidon2 nodes | Tree whose depth grows by one when it is full, with SHA-256 nodes, as in pa-evm (`contracts/src/libs/MerkleTree.sol` at `701a468`) |
| Delta | Point on Grumpkin: each quantity times its kind base, plus `rcv` times the generator | A commitment on a lattice that adds up (to design, step 4) |
| Signature in `token_logic` | ECDSA on P-256 | ML-DSA, FIPS 204 (step 5) |
| Leaf proofs, on the device | One ZK UltraHonk proof for the compliance unit and one for each resource logic, KZG on BN254 | One Jolt proof for the compliance of each action and one for each resource logic, as in arm-risc0; Akita with Whiteout |
| Step and root proofs, by any prover | UltraHonk recursion, KZG on BN254 | One Jolt aggregation guest checks the compliance and logic proofs of all actions and the balance, as `batch_aggregation` of arm-risc0; Akita without zero knowledge |
| Check on chain | gnark Groth16 wrap on BN254 | Open: see "The check on chain" |

Soundness of Akita and Whiteout is proved under Module-SIS in the classical random-oracle model (Whiteout paper, §2.6): the proof treats the hash as a random function and the attacker as a classical computer. A proof for an attacker with a quantum computer is open work.

## The shape of the guest programs

The Jolt code takes the layout of [anoma/arm-risc0](https://github.com/anoma/arm-risc0), the zkVM implementation of the resource machine with RISC Zero: `arm_core` for the types and the checks, `arm_gadgets` for checks that logics share, `arm` to prove and verify, one folder of `arm_circuits/` for each guest program, and `arm_tests`. Each guest program reads its witness, calls `constrain()` and returns its instance, so the tests run the same checks as plain code. Spec 005 starts this layout with `token_logic` (spec 005, research D14).

A guest program can loop. So the guest programs do not copy the shapes that UltraHonk forces on the Noir circuits:

- The compliance guest takes all consumed and created resources of an action, in any number, as the compliance guest of arm-risc0 does (`ComplianceWitness.resource_witnesses`). It needs no circuit for each count (`compliance_1` to `compliance_8`), and no step circuit that selects their keys.
- It runs the checks of a consumed resource only for a consumed resource, and those of a created resource only for a created one. A slot of a Noir circuit computes both.
- It computes a membership path to the depth of the root that it gets, not to a fixed maximum (spec 006, research D5).
- The aggregation guest loops over the actions and their proofs, as `batch_aggregation` of arm-risc0, and replaces the chain of step proofs and the root proof.

A Jolt proof shows its rounded trace length (Whiteout paper, §1.1), and a loop makes the trace longer for each resource and each level of the tree. The number of resources of an action is public already, because each of their tags is a public value, and the depth follows from the public root. A branch on a private value is different: a consumed ephemeral resource needs no membership path, so its run is shorter. The spec of step 6 must pad such runs, as spec 005 pads the skipped signature check (spec 005, FR-011).

## Steps

### 0. Measure Jolt (spec 005)

A workspace `jolt/`, in the layout of the section above, builds Jolt and proves the statement of `token_logic` in four proof modes. It changes nothing in the stack. Its guest program uses the statement hashes of step 1, as spec 006 defines them, and not the Poseidon2 hashes of today, because that is the statement that Jolt will prove. So all its user stories can start now. Its code stays on the branch `heueristik/jolt-workspace`, with an open pull request, and merges into `next` with step 6.

### 1. SHA-256 and the growing tree (protocol change, with step 6)

Replace Poseidon2 with SHA-256 in each hash that a proof or the contract computes (the domains of `crates/arm/src/hash.rs`), and the Merkle Mountain Belt with the growing tree.

Spec 006 specifies and plans this step. On 2026-12-18 it was parked until step 6 (spec 006, research D13). Under UltraHonk, SHA-256 makes the leaf proofs much larger. Step 6 replaces the Noir circuits, so most of the work for UltraHonk would go away. No user pays the gas of an append while no public chain has an AnomaVerifier. With Poseidon2 nodes, the growing tree costs more gas than the belt, so the tree cannot change alone.

- **Gain on chain**: an append of one leaf at 2^20 leaves costs 246,937 gas with the belt and Poseidon2 (typical append size 4), and 29,221 gas with the growing tree and keccak256 ([merkle-accumulators](https://github.com/heueristik/merkle-accumulators) v0.1.0, `contracts/snapshots/AppendGasBenchmark.json`). SHA-256 is a precompile at 60 gas plus 12 gas for each 32-byte word, plus 100 gas for the call (EIP-2929). The spec must measure the gas with SHA-256.
- **Gain for Jolt**: Jolt has inlines for SHA-256 (fast instructions in a guest program) and none for Poseidon2. With Akita, Jolt's `field-inline` speeds up only Akita's own 128-bit field (`tracer/Cargo.toml` of a16z/jolt at `a065660`), so Poseidon2 over BN254 runs as 256-bit arithmetic.
- **Gain in security**: SHA-256 is a NIST standard (FIPS 180-4).
- **Cost on the device, while UltraHonk proves**: one membership path, M5 Pro, bb 6.1.0, target `noir-recursive`, median of 3 runs of `bb prove --write_vk`, zero inputs:

| Node hash | Path length | Gates | Time | Peak memory |
|---|---|---|---|---|
| Poseidon2 (`arm::hash`), today | 67 | 10,003 | 0.09 s | 68 MB |
| SHA-256 of 64 bytes, two compressions | 32 | 508,887 | 1.21 s | 927 MB |
| Keccak-256, one permutation | 32 | 1,104,775 | 3.61 s | 2,188 MB |

  The whole proof of `compliance_2` takes 0.26 s today (M5 Pro, 2026-12-10, with the witness). The real circuits cost more, because each slot of a compliance circuit also computes the commitment and the nullifier with SHA-256: the compliance proof of a transfer grows from 18,357 to 874,371 gates, or to 445,964 with one circuit for each count of consumed resources (`bb gates`, 2026-12-18, [research of spec 006](006-sha256-commitment-tree/research.md), D6). From the ratio of the table above, that is an estimate of about 1.0 s for a transfer on the reference device. Keccak-256 is rejected: it costs about three times SHA-256 in UltraHonk, and saves about 100 gas for each node on chain (an estimate from the gas prices).
- The new AnomaVerifier of step 6 includes this change, so the change needs no migration of its own (constitution XI).

### 2. A prover interface that does not name the proof system (no protocol change)

Define the action proof and the aggregation proof as interfaces with their inputs, outputs, errors and guarantees (constitution VI), and make UltraHonk their first implementation. Then step 6 adds an implementation and changes no caller.

### 3. A constitution amendment

"Circuits in Noir for the resource machine" (constitution, The Stack) becomes "Guest programs in Rust for the resource machine". The amendment comes with step 6.

### 4. A delta on a lattice (research, then a protocol change with step 6)

The Grumpkin delta hides the quantities against any attacker, but its binding rests on discrete logarithms. An attacker who computes them finds a relation between the kind bases and the generator, and makes a balanced transaction that creates tokens. The new delta must add up, so that a solver can add the deltas of several parties without the quantities, and must bind under Module-SIS. It is a new construction, so it needs a written rationale and a review (constitution X). It needs ring arithmetic, which is slow in a BN254 circuit, so it comes only with the Jolt prover. Jolt has inlines for the number-theoretic transform (NTT), the fast multiplication of ring elements, in the order of FIPS 204.

### 5. A signature that holds against a quantum computer (with step 6)

`token_logic` checks ECDSA on P-256, which a quantum computer breaks. ML-DSA (FIPS 204) can replace it, with the same NTT inlines. The wallet then needs ML-DSA keys.

### 6. The prover switch (protocol change)

Action proofs, aggregation and the check on chain move together, with the protocol changes of steps 1, 4 and 5 and the amendment of step 3. A part move does not work: the UltraHonk step circuits check only UltraHonk proofs, and nothing on chain can check a Jolt proof today. Step 6 needs three things that do not exist on 2026-12-18:

| Need | State on 2026-12-18 |
|---|---|
| Whiteout in a release of Jolt | Draft pull request [a16z/jolt#2603](https://github.com/a16z/jolt/pull/2603), not merged. On main `b272601`, `akita` and `zk` together stop the build. |
| Recursion with Akita: a guest program that checks Akita proofs, and a proof of that run | The example `examples/akita-recursion` runs the checks in a guest, but "measures execution without proving the outer execution" (its README at `a065660`). |
| A check of the final proof on chain | Jolt has no EVM verifier. Issue [a16z/jolt#209](https://github.com/a16z/jolt/issues/209) was closed on 2026-10-26. |

### 7. Production

An independent review of Jolt, Akita, Whiteout and of each construction of this plan, before any production deployment (constitution X). Akita takes all its public matrices from one public seed, so it needs no trusted setup ([Akita paper](https://eprint.iacr.org/2026/1983), §4.3). Only a Groth16 wrap needs a multi-party setup.

## The check on chain

| Option | Gas | Holds against | State |
|---|---|---|---|
| Groth16 on BN254, today | the gas of today | Not the attacks of the BN254 warning | Rejected by the aim |
| Groth16 on BLS12-381 (EIP-2537), around the final Akita proof | about the same as on BN254 (gnark v0.16.4 exports the verifier, `backend/groth16/bls12-381/solidity.go`) | Classical attacks on BLS12-381 only; a pairing is not post-quantum | An interim step. With Akita inside, the wrap is the only curve. The circuit must emulate Akita's 128-bit field: not measured |
| An Akita verifier in Solidity | at least 1.7M gas for the calldata of a 106.7 KiB proof (16 gas for each nonzero byte, EIP-2028; size from Whiteout paper, Table 8), plus the check | Quantum attacks, as far as Akita holds | Does not exist |
| A hash-based proof around the final proof, checked directly | 0.90M–2.97M gas ([sol-spartan-whir](https://github.com/privacy-ethereum/sol-spartan-whir)), 2.78M ([monad-pq-zk](https://github.com/bensprks/monad-pq-zk)), 15.4M ([qVault](https://github.com/sherwood-cash/qvault)) | Quantum attacks | Unaudited research code |
| leanPCS | 31,680–63,328 gas in the prototype ([leanPCS#16](https://github.com/leanEthereum/leanPCS/pull/16)) | Quantum attacks | Needs a new EVM instruction, so a fork of each settlement chain |

The check on chain decides only soundness. The proofs that reach the chain carry no witness: the aggregation takes only zero-knowledge proofs, and Groth16 is perfectly zero-knowledge. So privacy does not depend on this choice.

## Wait or move in parts

- **Move now**: step 2 changes no protocol and makes step 6 smaller. Spec 005 measures Jolt on the statement of step 1, on its own branch.
- **With step 6**: step 1. It would save up to about 200,000 gas for each append (246,937 gas for the belt today, against the target of at most 50,000 in spec 006), but under UltraHonk the compliance proof of a transfer grows from 18,357 to at least 445,964 gates (spec 006, research). Spec 006 keeps its plan for step 6.
- **Research now**: steps 4 and 5 need designs and reviews before step 6 can use them.
- **Wait**: step 6. It needs all three rows of its table. Signals to watch: #2603 merged; a proved run in `examples/akita-recursion`; a check on chain at a gas that a transaction can pay.
- **Do not**: move to Jolt with Dory. It changes the proof system and keeps BN254.
- **To be faster**: build the missing recursion or the Solidity verifier ourselves, or with a16z and LayerZero. That is a research project of its own. Decide it apart from this plan.

## Not in this plan

- The encryption of payloads and discovery blobs (ECIES on Grumpkin). A quantum computer can read stored ciphertexts later, so it needs its own spec, with ML-KEM.
- The keys of the Nostr events and of the Ethereum accounts that pay gas (secp256k1).

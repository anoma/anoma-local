# AL experiment

This folder tests if AL can write the logics, the wallet rules and the solver rule of anoma-local, and what a proof of an AL derivation costs. It is an experiment. It is not for merge into `next`.

AL is a relational language that runs in AL-Ex, on Elixir. A derivation is the tree of the clauses that AL used to prove a goal. zkFOL proves some AL relations with an integer proof system (Zinc+).

## Contents

| Path | What it does |
| --- | --- |
| `al/intent_logic.al` | `circuits/crates/intent_logic` as AL relations (AL-Ex 0.6.1 syntax). |
| `al/intent_logic-0.8.0.al` | The same for AL 0.8.0, which takes all clauses of a method under one header. |
| `al/token.al` | `circuits/crates/token_logic`, the coin selection and the balance check of `crates/wallet`. |
| `al/matching.al` | The rule of the `Matcher` of `crates/solver`: fill the most submissions whose orders balance. |
| `al/intents.al` | Example intents: a limit order with partial fills, a sealed-bid auction, an order open only to holders of a credential. |
| `elixir/poseidon2.ex`, `elixir/p256.ex` | The hash and the signature check, as AL natives. |
| `elixir/run_*.exs` | Run the AL relations on accepting and rejecting cases, and time them. |
| `noir/intent_logic_al` | A hand-written Noir checker of one fixed AL derivation of `intent_logic`: the circuit that a compiler from AL to Noir would make. |
| `scripts/measure.sh` | Gates and proving time of one circuit, with the targets of `crates/prover`. |
| `scripts/mcp_choose.sh` | Sends `al/matching.al` and a query to the MCP server of an AL 0.8.0 node, as a solver would. |
| `zkfol/*.exs` | zkFOL proofs of a Poseidon2 S-box (x^5 mod p) over the BN254 field. |

## Run

AL-Ex 0.6.1 and AL 0.8.0 run from their own checkouts:

```bash
mix run <experiments/al>/elixir/run_intent_logic.exs <experiments/al> al/intent_logic.al
```

```bash
mix run <experiments/al>/elixir/run_token.exs <experiments/al>
```

```bash
mix run <experiments/al>/elixir/run_matching.exs <experiments/al>
```

The Noir measurement needs nargo 1.0.0 and bb 6.1.0:

```bash
elixir elixir/write_inputs.exs . <inputs dir>
```

```bash
scripts/measure.sh noir intent_logic_al <inputs dir>/intent_logic_al <work dir> 7
```

For `scripts/mcp_choose.sh`, start AL 0.8.0 with `AL_MNESIA_DISTRIBUTED=false mix run --no-halt`. A start with a distributed store stopped with `unknown_branch_history` on an empty store.

## Results (2026-12-17, one Mac)

- `intent_logic.al` gives the expected answer in 12 of 12 cases, on AL-Ex 0.6.1 and on AL 0.8.0. The median check takes 2.5 to 2.7 ms.
- `token.al` gives the expected answer in 13 of 13 cases. AL had to state the low-s rule of P-256 itself: the OpenSSL check accepts a high s.
- `intents.al` gives the expected answer in 13 of 13 cases. The relation that checks the winner of the auction also finds it.
- `matching.al` gives the expected answer in 5 of 5 cases. It tries each subset of the submissions: 22 ms for 8, 85 ms for 10, 492 ms for 12.
- The derivation trace of AL-Ex records no native call and no goal after a native call in the same clause.
- `bb gates`: `intent_logic` 4,182, `intent_logic_al` 4,234. Median proving time over 7 runs: 0.0598 s and 0.0603 s.
- zkFOL 0.7.0 proved no x^5 mod p with p of 7919 or more and x of 5000 or more: the verifier rejected the proof. With the reduction written out and p the BN254 modulus, it gave no result in 600 s.

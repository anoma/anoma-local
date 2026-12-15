# Indexer

A [Ponder](https://ponder.sh) indexer of the events of the `AnomaVerifier`. It writes the transactions, actions, payloads, forwarder calls and commitment tree roots of a verifier into a database, and serves them as GraphQL and as SQL over HTTP. It runs in two ways:

- **Public instance**: Anoma or anyone runs it on Postgres, for explorers, statistics and tools.
- **Local instance**: a user runs it on their own machine with one command. It keeps its data in PGlite, a Postgres in WebAssembly, in `.ponder/`, so there is no Docker and no database to install.

## What it stores

| Table | Content |
| --- | --- |
| `transaction` | One `execute` call and its action digest. One EVM transaction can hold several calls. |
| `action` | One action, with its consumed and created resources. |
| `consumedResource` | The nullifier and the logic ref of one consumed resource (null if the resource has no external calls, as the verifier emits zero for it), and its position among the consumed resources of its action. |
| `createdResource` | The commitment and the logic ref of one created resource (null if the resource has no external calls), its position among the created resources of its action, and the position of the commitment in the commitment tree (`commitmentLeafIndex`). |
| `payload` | One blob of a resource whose deletion criterion is `Never`, with its kind: `Resource`, `Discovery`, `External` or `Application`. |
| `forwarderCall` | The forwarder, the input and the output of one forwarder call. |
| `commitmentTreeRoot` | A root of the commitment tree and the number of commitments under it. |
| `commitmentTree` | The number of commitments and the latest root of each verifier. |
| `executeCount` | The number of `execute` calls of a verifier in one EVM transaction, from which the indexer links the actions and forwarder calls to their call. |

The SQL names of the tables and the columns are in snake case, for example `consumed_resource.action_id`. Each row of an event has the chain ID, the verifier, the EVM transaction hash, the block number, the log index and the block timestamp of its event. The hex values, the addresses included, are in lowercase.

A wallet finds its resources with the `Discovery` payloads, and proves a consumed resource with the commitments in the order of `commitmentLeafIndex` and a root from `commitmentTreeRoot`. The nonce of a created resource comes from its `index` and the nullifiers of its action in the order of their `index`.

## Requirements

- Node.js 22.15 or later and pnpm 9.15.9, the version of `packageManager` in `package.json`. Without pnpm on the `PATH`, set `PNPM="npx --yes pnpm@9.15.9"` for the just recipes.
- Postgres only for a public instance.

## Configuration

`ponder.config.ts` indexes one verifier on one chain. Environment variables change it:

| Variable | Default |
| --- | --- |
| `INDEXER_RPC_URL` | `http://127.0.0.1:8545`, the RPC of anvil |
| `INDEXER_CHAIN_ID` | `31337`, the chain ID of anvil |
| `INDEXER_ANOMA_VERIFIER_ADDRESS` | The address of the verifier that the end-to-end tests deploy on a new anvil chain |
| `INDEXER_START_BLOCK` | `0` |
| `DATABASE_URL` | Not set: the indexer uses PGlite in `.ponder/pglite`. Set: the indexer uses the Postgres at this URL. |
| `DATABASE_SCHEMA` | The Postgres schema of `pnpm start`. Each instance needs its own schema. |

Ponder also reads these variables from `.env.local` in this folder. The start block must be at or before the deployment block of the verifier: the indexer counts the commitments from the deployment, and it stops with an error on a verifier without its first root. The indexer keeps no copy of the RPC answers for the chain ID of anvil, because a new anvil chain has other blocks under the same chain ID.

The ABI of the indexed events comes from the Rust bindings of `IAnomaVerifier`: `just indexer-codegen` writes `generated/i-anoma-verifier-abi.ts` from `crates/bindings/src/generated/i_anoma_verifier.rs`. The other recipes run it first.

## Run a local instance

From the repository root:

```bash
just indexer-local
```

The recipe installs the packages, indexes the chain into `.ponder/pglite` and serves it at `http://localhost:42069`. After a stop, it continues from the last finalized block. After a change of the indexer code, delete `indexer/.ponder`: Ponder refuses the tables of other code ("previously used by a different Ponder app"), and the indexer then indexes the chain again from the start block.

For development, `just indexer-dev` runs Ponder with a terminal view. It indexes the chain again at each start and at each change of the code.

## Run a public instance

In this folder, with your Postgres, chain and verifier:

```bash
pnpm install --frozen-lockfile && pnpm codegen
```

```bash
DATABASE_URL=postgresql://user:password@host:5432/database DATABASE_SCHEMA=anoma_indexer INDEXER_RPC_URL=https://rpc.example INDEXER_CHAIN_ID=11155111 INDEXER_ANOMA_VERIFIER_ADDRESS=0x... INDEXER_START_BLOCK=1234567 pnpm start
```

`/health` returns 200 when the process runs, and `/ready` returns 200 when the indexer has indexed the finalized blocks of the chain. After that, the indexer indexes each new block.

## Query

- GraphQL: `http://localhost:42069/graphql`. A browser gets GraphiQL there. The fields of the relations are `transaction.actions`, `transaction.forwarderCalls`, `action.transaction`, `action.consumed`, `action.created` and the `transaction` or `action` of a resource or forwarder call.
- SQL over HTTP: `http://localhost:42069/sql`, for [`@ponder/client`](https://ponder.sh/docs/query/sql-over-http). The server accepts only one `SELECT` statement in a read-only transaction, and stops a query after 500 ms.

A live query follows new events. The client opens a Server-Sent Events stream, and the server sends the result again each time that it changes. The server accepts live queries when `/ready` returns 200. This client prints the five newest commitments at each change:

```ts
import { createClient, desc } from "@ponder/client";

import * as schema from "./ponder.schema.ts";

const client = createClient("http://localhost:42069/sql", { schema });
const { createdResource } = schema;

client.live(
  (db) =>
    db
      .select({ commitment: createdResource.commitment, leafIndex: createdResource.commitmentLeafIndex })
      .from(createdResource)
      .orderBy(desc(createdResource.commitmentLeafIndex))
      .limit(5),
  (rows) => console.log(rows),
  (error) => console.error(error)
);
```

`client.live` gives no first result. Read the first result with the same query on `client.db`.

## PGlite on a long chain

A local instance indexed an anvil chain of 20,005 blocks with 20,000 EVM transactions to the verifier. The chain has 336,508 events: 22,857 `execute` calls, 45,720 actions, 68,416 consumed and 45,631 created resources, 222,408 payloads and 22,665 forwarder calls. The machine is an Apple M5 Pro with 64 GB of memory and Node.js 26.

| Measure | Result |
| --- | --- |
| Index the chain from block 0 until `/ready` returns 200 | 4.4 and 5.1 minutes in two runs |
| Peak memory of the process | 1.4 GB |
| Size of `.ponder/pglite` | 623 MB after the first indexing, 371 MB after a restart |
| A new block in the query results | 0.7 s after the block |
| Restart on the full database | `/ready` after 2.2 s, and the newest 180 blocks after 26 s more |

For the chain ID of anvil, Ponder takes the newest 180 blocks as not final. After a restart, it deletes their rows and indexes them again.

Queries on the full database, after a first run of each:

| Query | Time |
| --- | --- |
| GraphQL: the payloads of one tag | 47 ms |
| GraphQL: 1,000 `Discovery` payloads after a block | 40 ms |
| GraphQL: 1,000 commitments in the order of `commitmentLeafIndex`, from leaf 0 or from leaf 40,000 | 12 ms |
| GraphQL: the number of payloads (`totalCount`) | 44 ms |
| SQL: all 114,053 `Discovery` payloads with their tags and blobs | 0.41 s |

PGlite holds a chain of this size on one machine. The SQL over HTTP stops a query after 500 ms, so on a longer chain read a large table in block ranges. PGlite runs in the process of Ponder and has one connection, so a public instance for many users runs on Postgres.

## Privacy

The queries to an indexer show which tags and payloads a wallet reads. The operator of a remote indexer sees each query, its time and its IP address, and a live query shows the interest of a wallet over time. So a wallet reads every event from its own RPC by default (spec 001, research D9), and the indexer is for tools and for users who run it on their own machine. A local instance reads every event of the verifier from its RPC, so the RPC does not learn which resources the user looks for. A wallet that queries an indexer of another party should read whole tables, for example all `Discovery` payloads after a block, and filter them on the device.

## License

The indexer is under the Apache-2.0 license of the repository. Ponder is under the MIT license, and the other packages that the indexer runs are under MIT, Apache-2.0, ISC, BSD, BlueOak-1.0.0, MPL-2.0 and 0BSD licenses: no license limits who runs an instance, on how many machines, or for how many users.

## Checks

`just indexer-check` runs the format check, the type check, the lint and the tests. The tests run the handlers on simulated events with a store in memory that keeps the rules of Ponder's `context.db` (`test/indexer.ts`), without a chain. `test/config.test.ts` checks that `ponder.config.ts` indexes the events of `IAnomaVerifier` in `crates/bindings`, and that a handler registers for each of them.

import { ponder } from "ponder:registry";
import { executeCount, forwarderCall, transaction } from "ponder:schema";

import { eventId, executeCountId, transactionId } from "./ids.js";
import { eventMetadata } from "./metadata.js";

// `execute` is `nonReentrant` and emits `TransactionExecuted` last, so the events of a verifier
// between two `TransactionExecuted` events in one EVM transaction belong to one `execute` call.
ponder.on("AnomaVerifier:TransactionExecuted", async ({ event, context }) => {
  const metadata = eventMetadata(event, context.chain.id);
  const id = executeCountId(metadata);
  const count = await context.db.find(executeCount, { id });

  const executeIndex = count?.count ?? 0;
  await context.db
    .insert(executeCount)
    .values({ id, count: executeIndex + 1 })
    .onConflictDoUpdate({ count: executeIndex + 1 });
  await context.db.insert(transaction).values({
    id: transactionId(metadata, executeIndex),
    ...metadata,
    actionDigest: event.args.actionDigest,
  });
});

ponder.on("AnomaVerifier:ForwarderCallExecuted", async ({ event, context }) => {
  const metadata = eventMetadata(event, context.chain.id);
  const count = await context.db.find(executeCount, { id: executeCountId(metadata) });

  await context.db.insert(forwarderCall).values({
    id: eventId(metadata),
    ...metadata,
    transactionId: transactionId(metadata, count?.count ?? 0),
    forwarder: event.args.untrustedForwarder,
    input: event.args.input,
    output: event.args.output,
  });
});

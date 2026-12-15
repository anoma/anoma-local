import { ponder } from "ponder:registry";
import {
  action,
  commitmentTree,
  consumedResource,
  createdResource,
  executeCount,
} from "ponder:schema";
import type { Hex } from "viem";

import { commitmentTreeId, eventId, executeCountId, resourceId, transactionId } from "./ids.js";
import { eventMetadata } from "./metadata.js";

// The verifier appends the commitments in the order of the events and of the commitments in each
// event, so the leaf index of a commitment is the leaf count of the tree before it.
ponder.on("AnomaVerifier:ActionExecuted", async ({ event, context }) => {
  const metadata = eventMetadata(event, context.chain.id);
  const treeId = commitmentTreeId(metadata);
  const [tree, count] = await Promise.all([
    context.db.find(commitmentTree, { id: treeId }),
    context.db.find(executeCount, { id: executeCountId(metadata) }),
  ]);
  if (!tree) {
    throw new Error(
      `Chain ${metadata.chainId} verifier ${metadata.verifier} has no commitment tree: ` +
        `the start block must be at or before the deployment block of the verifier`
    );
  }

  const { nullifiers, consumedLogicRefs, commitments, createdLogicRefs } = event.args;
  const actionId = eventId(metadata);
  await context.db
    .update(commitmentTree, { id: treeId })
    .set({ leafCount: tree.leafCount + BigInt(commitments.length) });
  await context.db.insert(action).values({
    id: actionId,
    ...metadata,
    transactionId: transactionId(metadata, count?.count ?? 0),
  });
  await context.db.insert(consumedResource).values(
    nullifiers.map((nullifier, index) => ({
      id: resourceId(metadata, "consumed", index),
      ...metadata,
      actionId,
      nullifier,
      logicRef: logicRef(consumedLogicRefs, index),
      index,
    }))
  );
  await context.db.insert(createdResource).values(
    commitments.map((commitment, index) => ({
      id: resourceId(metadata, "created", index),
      ...metadata,
      actionId,
      commitment,
      commitmentLeafIndex: tree.leafCount + BigInt(index),
      logicRef: logicRef(createdLogicRefs, index),
      index,
    }))
  );
});

/** The word that the verifier emits for the logic ref of a resource without external calls. */
const HIDDEN_LOGIC_REF = `0x${"0".repeat(64)}`;

/**
 * The logic ref at `index`, or null if the resource hides it; the verifier emits one logic ref for each tag.
 */
function logicRef(logicRefs: readonly Hex[], index: number): Hex | null {
  const ref = logicRefs[index];
  if (ref === undefined) {
    throw new Error(`The ActionExecuted event has no logic ref for tag ${index}`);
  }
  return ref.toLowerCase() === HIDDEN_LOGIC_REF ? null : ref;
}

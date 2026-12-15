import { ponder } from "ponder:registry";
import { commitmentTree, commitmentTreeRoot } from "ponder:schema";

import { commitmentTreeId, eventId } from "./ids.js";
import { eventMetadata } from "./metadata.js";

// The constructor emits the root of the empty tree, so the tree of a verifier exists from its
// deployment block.
ponder.on("AnomaVerifier:CommitmentTreeRootAdded", async ({ event, context }) => {
  const metadata = eventMetadata(event, context.chain.id);
  const treeId = commitmentTreeId(metadata);
  const tree = await context.db.find(commitmentTree, { id: treeId });

  const leafCount = tree?.leafCount ?? 0n;
  await context.db
    .insert(commitmentTree)
    .values({
      id: treeId,
      chainId: metadata.chainId,
      verifier: metadata.verifier,
      leafCount,
      latestRoot: event.args.root,
    })
    .onConflictDoUpdate({ latestRoot: event.args.root });
  await context.db.insert(commitmentTreeRoot).values({
    id: eventId(metadata),
    ...metadata,
    root: event.args.root,
    leafCount,
  });
});

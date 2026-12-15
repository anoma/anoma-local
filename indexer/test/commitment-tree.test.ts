import {
  action,
  commitmentTree,
  commitmentTreeRoot,
  consumedResource,
  createdResource,
} from "ponder:schema";
import { describe, expect, it } from "vitest";

import { createTestIndexer } from "./indexer.js";
import { actionExecuted, bytes32, deployment, evmTransaction, executeEnd } from "./simulate.js";

// The indexer stores the roots that the events carry, so the roots are only labels here.
const EMPTY_TREE_ROOT = bytes32(0xe0);
const ROOT_AFTER_TWO = bytes32(0xe2);
const ROOT_AFTER_THREE = bytes32(0xe3);

describe("ActionExecuted", () => {
  it("gives each commitment the leaf count of the tree before it", async () => {
    const indexer = createTestIndexer();

    await indexer.process([
      ...deployment(1, EMPTY_TREE_ROOT),
      ...evmTransaction(2, [
        actionExecuted([bytes32(0xa0)], [bytes32(0xc0), bytes32(0xc1)]),
        ...executeEnd(ROOT_AFTER_TWO, bytes32(0xd0)),
      ]),
      ...evmTransaction(3, [
        actionExecuted([bytes32(0xa1), bytes32(0xa2)], [bytes32(0xc2)]),
        ...executeEnd(ROOT_AFTER_THREE, bytes32(0xd1)),
      ]),
    ]);

    const created = indexer.getAll(createdResource);
    const leafIndices = Object.fromEntries(
      created.map((row) => [row.commitment, row.commitmentLeafIndex])
    );
    expect(leafIndices).toEqual({
      [bytes32(0xc0)]: 0n,
      [bytes32(0xc1)]: 1n,
      [bytes32(0xc2)]: 2n,
    });

    const roots = indexer.getAll(commitmentTreeRoot);
    const leafCounts = Object.fromEntries(roots.map((row) => [row.root, row.leafCount]));
    expect(leafCounts).toEqual({
      [EMPTY_TREE_ROOT]: 0n,
      [ROOT_AFTER_TWO]: 2n,
      [ROOT_AFTER_THREE]: 3n,
    });

    const [tree] = indexer.getAll(commitmentTree);
    expect(tree).toMatchObject({ leafCount: 3n, latestRoot: ROOT_AFTER_THREE });
  });

  it("gives each resource its position among the consumed or created resources of its action", async () => {
    const indexer = createTestIndexer();

    await indexer.process([
      ...deployment(1, EMPTY_TREE_ROOT),
      ...evmTransaction(2, [
        actionExecuted([bytes32(0xa0), bytes32(0xa1)], [bytes32(0xc0), bytes32(0xc1)]),
        ...executeEnd(ROOT_AFTER_TWO, bytes32(0xd0)),
      ]),
    ]);

    const consumed = indexer.getAll(consumedResource);
    expect(Object.fromEntries(consumed.map((row) => [row.nullifier, row.index]))).toEqual({
      [bytes32(0xa0)]: 0,
      [bytes32(0xa1)]: 1,
    });
    const created = indexer.getAll(createdResource);
    expect(Object.fromEntries(created.map((row) => [row.commitment, row.index]))).toEqual({
      [bytes32(0xc0)]: 0,
      [bytes32(0xc1)]: 1,
    });
    const [actionRow] = indexer.getAll(action);
    expect(new Set([...consumed, ...created].map((row) => row.actionId))).toEqual(
      new Set([actionRow.id])
    );
  });

  it("errors on a verifier without the root of its deployment", async () => {
    const indexer = createTestIndexer();

    const processing = indexer.process(
      evmTransaction(2, [
        actionExecuted([bytes32(0xa0)], [bytes32(0xc0)]),
        ...executeEnd(ROOT_AFTER_TWO, bytes32(0xd0)),
      ])
    );

    await expect(processing).rejects.toThrow(/has no commitment tree/);
  });
});

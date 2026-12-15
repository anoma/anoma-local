import { consumedResource, createdResource } from "ponder:schema";
import { describe, expect, it } from "vitest";

import { createTestIndexer } from "./indexer.js";
import { bytes32, deployment, evmTransaction, executeEnd } from "./simulate.js";

const HIDDEN = bytes32(0);
const REVEALED = bytes32(0x10);

describe("ActionExecuted", () => {
  it("stores no logic ref for a resource that hides it", async () => {
    const indexer = createTestIndexer();

    await indexer.process([
      ...deployment(1, bytes32(0xe0)),
      ...evmTransaction(2, [
        {
          name: "ActionExecuted",
          args: {
            nullifiers: [bytes32(0xa0), bytes32(0xa1)],
            consumedLogicRefs: [HIDDEN, REVEALED],
            commitments: [bytes32(0xc0)],
            createdLogicRefs: [HIDDEN],
          },
        },
        ...executeEnd(bytes32(0xe1), bytes32(0xd0)),
      ]),
    ]);

    const consumed = indexer.getAll(consumedResource);
    expect(Object.fromEntries(consumed.map((row) => [row.nullifier, row.logicRef]))).toEqual({
      [bytes32(0xa0)]: null,
      [bytes32(0xa1)]: REVEALED,
    });
    const created = indexer.getAll(createdResource);
    expect(created.map((row) => row.logicRef)).toEqual([null]);
  });
});

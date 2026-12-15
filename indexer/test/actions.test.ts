import { createTestIndexer } from "envio";
import { describe, expect, it } from "vitest";

import { bytes32, deployment, evmTransaction, executeEnd } from "./simulate.js";

const CHAIN_ID = 31337;
const HIDDEN = bytes32(0);
const REVEALED = bytes32(0x10);

describe("ActionExecuted", () => {
  it("stores no logic ref for a resource that hides it", async () => {
    const indexer = createTestIndexer();

    await indexer.process({
      chains: {
        [CHAIN_ID]: {
          simulate: [
            ...deployment(1, bytes32(0xe0)),
            ...evmTransaction(2, [
              {
                contract: "AnomaVerifier",
                event: "ActionExecuted",
                params: {
                  nullifiers: [bytes32(0xa0), bytes32(0xa1)],
                  consumedLogicRefs: [HIDDEN, REVEALED],
                  commitments: [bytes32(0xc0)],
                  createdLogicRefs: [HIDDEN],
                },
              } as const,
              ...executeEnd(bytes32(0xe1), bytes32(0xd0)),
            ]),
          ],
        },
      },
    });

    const consumed = await indexer.ConsumedResource.getAll();
    expect(
      Object.fromEntries(consumed.map((entity) => [entity.nullifier, entity.logicRef ?? null]))
    ).toEqual({ [bytes32(0xa0)]: null, [bytes32(0xa1)]: REVEALED });
    const created = await indexer.CreatedResource.getAll();
    expect(created.map((entity) => entity.logicRef ?? null)).toEqual([null]);
  });
});

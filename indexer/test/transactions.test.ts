import { action, createdResource, forwarderCall, transaction } from "ponder:schema";
import { describe, expect, it } from "vitest";

import { createTestIndexer } from "./indexer.js";
import { actionExecuted, bytes32, deployment, evmTransaction, executeEnd } from "./simulate.js";

const FIRST_DIGEST = bytes32(0xd0);
const SECOND_DIGEST = bytes32(0xd1);

describe("TransactionExecuted", () => {
  it("links the actions and forwarder calls of each execute call in one EVM transaction", async () => {
    const indexer = createTestIndexer();

    await indexer.process([
      ...deployment(1, bytes32(0xe0)),
      ...evmTransaction(2, [
        actionExecuted([bytes32(0xa0)], [bytes32(0xc0)]),
        {
          name: "ForwarderCallExecuted",
          args: {
            untrustedForwarder: "0x000000000000000000000000000000000000f0f0",
            input: "0x01",
            output: "0x02",
          },
        },
        ...executeEnd(bytes32(0xe1), FIRST_DIGEST),
        actionExecuted([bytes32(0xa1)], [bytes32(0xc1)]),
        ...executeEnd(bytes32(0xe2), SECOND_DIGEST),
      ]),
    ]);

    const digestOf = Object.fromEntries(
      indexer.getAll(transaction).map((row) => [row.id, row.actionDigest])
    );
    expect(Object.values(digestOf).sort()).toEqual([FIRST_DIGEST, SECOND_DIGEST]);

    const transactionOfAction = Object.fromEntries(
      indexer.getAll(action).map((row) => [row.id, row.transactionId])
    );
    const digestOfCommitment = Object.fromEntries(
      indexer
        .getAll(createdResource)
        .map((row) => [row.commitment, digestOf[transactionOfAction[row.actionId]]])
    );
    expect(digestOfCommitment).toEqual({
      [bytes32(0xc0)]: FIRST_DIGEST,
      [bytes32(0xc1)]: SECOND_DIGEST,
    });

    const [call] = indexer.getAll(forwarderCall);
    expect(digestOf[call.transactionId]).toBe(FIRST_DIGEST);
  });
});

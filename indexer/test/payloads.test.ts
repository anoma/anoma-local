import { payload } from "ponder:schema";
import type { Hex } from "viem";
import { describe, expect, it } from "vitest";

import { createTestIndexer } from "./indexer.js";
import { bytes32, evmTransaction } from "./simulate.js";

describe("the payload events", () => {
  it("store the kind of each payload", async () => {
    const indexer = createTestIndexer();
    const args = (blob: Hex) => ({ tag: bytes32(0xc0), index: 0n, blob });

    await indexer.process(
      evmTransaction(2, [
        { name: "ResourcePayload", args: args("0x01") },
        { name: "DiscoveryPayload", args: args("0x02") },
        { name: "ExternalPayload", args: args("0x03") },
        { name: "ApplicationPayload", args: args("0x04") },
      ])
    );

    const payloads = indexer.getAll(payload);
    const kindOf = Object.fromEntries(payloads.map((row) => [row.blob, row.kind]));
    expect(kindOf).toEqual({
      "0x01": "Resource",
      "0x02": "Discovery",
      "0x03": "External",
      "0x04": "Application",
    });
  });
});

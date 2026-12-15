import type { Address, Hex } from "viem";

/** The fields of an event that the handlers read to locate it. */
export interface EventLocation {
  log: { address: Address; logIndex: number };
  block: { number: bigint; timestamp: bigint };
  transaction: { hash: Hex };
}

/** The fields that each event entity stores about its event. */
export type EventMetadata = ReturnType<typeof eventMetadata>;

/** The fields that each event entity stores about `event` on the chain `chainId`. */
export function eventMetadata(event: EventLocation, chainId: number) {
  return {
    chainId,
    // The ids take the address in lowercase, as the hex columns store it.
    verifier: event.log.address.toLowerCase() as Hex,
    txHash: event.transaction.hash,
    blockNumber: event.block.number,
    logIndex: event.log.logIndex,
    timestamp: event.block.timestamp,
  };
}

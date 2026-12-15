import type { EventMetadata } from "./metadata.js";

/** The id of the entity that one event creates. */
export function eventId(event: EventMetadata): string {
  return `${event.chainId}_${event.blockNumber}_${event.logIndex}`;
}

/** The id of the resource at `index` among the consumed or the created resources of the action of an event. */
export function resourceId(
  event: EventMetadata,
  role: "consumed" | "created",
  index: number
): string {
  return `${eventId(event)}_${role}_${index}`;
}

/** The id of the commitment tree of a verifier. */
export function commitmentTreeId(event: EventMetadata): string {
  return `${event.chainId}_${event.verifier}`;
}

/** The id of the `execute` count of a verifier in the EVM transaction of an event. */
export function executeCountId(event: EventMetadata): string {
  return `${event.chainId}_${event.verifier}_${event.txHash}`;
}

/** The id of the `execute` call at a position in its EVM transaction. */
export function transactionId(event: EventMetadata, executeIndex: number): string {
  return `${executeCountId(event)}_${executeIndex}`;
}

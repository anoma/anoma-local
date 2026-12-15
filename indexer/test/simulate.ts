import type { Event, EventNames } from "ponder:registry";
import type { Hex } from "viem";

import config from "../ponder.config.js";
import type { EventLocation } from "../src/handlers/metadata.js";

/** The name of each event of the AnomaVerifier. */
type EventName = Exclude<EventNames extends `AnomaVerifier:${infer Name}` ? Name : never, "setup">;

/** An event of the AnomaVerifier and its arguments. */
export type SimulatedEvent = {
  [Name in EventName]: { name: Name; args: Event<`AnomaVerifier:${Name}`>["args"] };
}[EventName];

/** A simulated event at its place on the chain. */
export type LocatedEvent = SimulatedEvent & EventLocation;

/** A 32-byte hex value whose last bytes hold `value`. */
export function bytes32(value: number): Hex {
  return `0x${value.toString(16).padStart(64, "0")}`;
}

/**
 * The events of one EVM transaction of the configured verifier, in the block with the same number
 * as `hash`.
 */
export function evmTransaction(block: number, events: SimulatedEvent[]): LocatedEvent[] {
  return events.map((event, logIndex) => ({
    ...event,
    log: { address: config.contracts.AnomaVerifier.address, logIndex },
    block: { number: BigInt(block), timestamp: BigInt(block * 12) },
    transaction: { hash: bytes32(block) },
  }));
}

/** The events that the verifier constructor emits. */
export function deployment(block: number, emptyTreeRoot: Hex): LocatedEvent[] {
  return evmTransaction(block, [
    { name: "CommitmentTreeRootAdded", args: { root: emptyTreeRoot } },
  ]);
}

/** The `ActionExecuted` event of an action that consumes `nullifiers` and creates `commitments`. */
export function actionExecuted(nullifiers: Hex[], commitments: Hex[]): SimulatedEvent {
  return {
    name: "ActionExecuted",
    args: {
      nullifiers,
      consumedLogicRefs: nullifiers.map(() => bytes32(0x10)),
      commitments,
      createdLogicRefs: commitments.map(() => bytes32(0x11)),
    },
  };
}

/** The events that end an `execute` call: the new root, then `TransactionExecuted`. */
export function executeEnd(root: Hex, actionDigest: Hex): SimulatedEvent[] {
  return [
    { name: "CommitmentTreeRootAdded", args: { root } },
    { name: "TransactionExecuted", args: { actionDigest } },
  ];
}

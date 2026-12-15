import { readFileSync } from "node:fs";

import { parseAbiItem } from "viem";
import type { AbiEvent } from "viem";
import { describe, expect, it } from "vitest";

import config from "../ponder.config.js";
import "./indexer.js";
import { handlers } from "./registry.js";

const bindings = readFileSync(
  new URL("../../crates/bindings/src/generated/i_anoma_verifier.rs", import.meta.url),
  "utf8"
);
// The doc comment of the bindings starts with the Solidity source of the whole interface.
const interfaceSource = /^interface IAnomaVerifier \{$(.*?)^\}$/ms.exec(bindings)?.[1] ?? "";
const interfaceEvents = [...interfaceSource.matchAll(/^\s*(event .+);$/gm)].map(
  (match) => parseAbiItem(match[1] ?? "") as AbiEvent
);
const configEvents = config.contracts.AnomaVerifier.abi.filter(
  (item): item is Extract<typeof item, { type: "event" }> => item.type === "event"
);

describe("ponder.config.ts", () => {
  it("indexes each event of IAnomaVerifier", () => {
    assert(interfaceEvents.length > 0, "the bindings declare the events of IAnomaVerifier");

    expect(configEvents.map(signature).sort()).toEqual(interfaceEvents.map(signature).sort());
  });

  it("has a handler for each event that it indexes", () => {
    const eventNames = configEvents.map(({ name }) => `AnomaVerifier:${name}`);

    expect([...handlers.keys()].sort()).toEqual(eventNames.sort());
  });
});

/** The name, the parameter types and names, and the indexed parameters of an event. */
function signature(event: AbiEvent): string {
  const parameters = event.inputs.map(
    (input) => `${input.type}${input.indexed ? " indexed" : ""} ${input.name}`
  );
  return `${event.name}(${parameters.join(", ")})`;
}

function assert(condition: boolean, premise: string): asserts condition {
  expect(condition, premise).toBe(true);
}

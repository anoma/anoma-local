// Writes the JSON ABI of the IAnomaVerifier bindings as a TypeScript constant, from which Ponder
// infers the event types.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const bindings = new URL(
  "../../crates/bindings/src/generated/i_anoma_verifier.rs",
  import.meta.url
);
const output = new URL("../generated/i-anoma-verifier-abi.ts", import.meta.url);

const json = /JSON ABI:\n```json\n(.*?)\n```/s.exec(readFileSync(bindings, "utf8"))?.[1];
if (json === undefined) {
  throw new Error(`The doc comment of ${bindings.pathname} has no JSON ABI`);
}
const abi = JSON.stringify(JSON.parse(json), null, 2);

mkdirSync(new URL(".", output), { recursive: true });
writeFileSync(output, `export const iAnomaVerifierAbi = ${abi} as const;\n`);

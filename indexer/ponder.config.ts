import { createConfig } from "ponder";
import { isAddress } from "viem";

import { iAnomaVerifierAbi } from "./generated/i-anoma-verifier-abi.js";

/** The default chain ID of anvil. */
const ANVIL_CHAIN_ID = 31337;

const chainId = integer("INDEXER_CHAIN_ID", ANVIL_CHAIN_ID);
// The default is the AnomaVerifier that `Chain::deploy` of crates/integration-test deploys on a
// new anvil chain: the second contract of the first anvil account.
const verifier =
  process.env.INDEXER_ANOMA_VERIFIER_ADDRESS ?? "0xe7f1725E7734CE288F8367e1Bb143E90bb3F0512";
if (!isAddress(verifier)) {
  throw new Error(`INDEXER_ANOMA_VERIFIER_ADDRESS is not an address: ${verifier}`);
}

export default createConfig({
  chains: {
    settlement: {
      id: chainId,
      rpc: process.env.INDEXER_RPC_URL ?? "http://127.0.0.1:8545",
      // A new anvil chain has other blocks under the same chain ID, so the cached RPC answers of
      // an old one are wrong.
      cacheRpcRequests: chainId !== ANVIL_CHAIN_ID,
    },
  },
  contracts: {
    AnomaVerifier: {
      abi: iAnomaVerifierAbi,
      chain: "settlement",
      address: verifier,
      // The leaf indices count the commitments from the deployment, so the start block must be at
      // or before the deployment block of the verifier.
      startBlock: integer("INDEXER_START_BLOCK", 0),
    },
  },
});

/** The non-negative integer in the environment variable `name`, or `fallback` if it is not set. */
function integer(name: string, fallback: number): number {
  const value = process.env[name];
  if (value === undefined) {
    return fallback;
  }
  const parsed = Number(value);
  if (!/^\d+$/.test(value) || !Number.isSafeInteger(parsed)) {
    throw new Error(`${name} is not a non-negative integer: "${value}"`);
  }
  return parsed;
}

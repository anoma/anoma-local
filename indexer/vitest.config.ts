import { fileURLToPath } from "node:url";

import { defineConfig } from "vitest/config";

export default defineConfig({
  resolve: {
    alias: {
      // Only a running Ponder app provides these modules: the tests take the schema itself and
      // record the handlers.
      "ponder:registry": fileURLToPath(new URL("./test/registry.ts", import.meta.url)),
      "ponder:schema": fileURLToPath(new URL("./ponder.schema.ts", import.meta.url)),
    },
  },
  test: {
    include: ["test/**/*.test.ts"],
  },
});

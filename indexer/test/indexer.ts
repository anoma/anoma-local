import { readdirSync } from "node:fs";

import type { PgTable } from "ponder";

import { handlers } from "./registry.js";
import type { LocatedEvent } from "./simulate.js";

/** The chain ID that the simulated events have. */
const CHAIN_ID = 31337;

// Ponder runs each module under src/ except the API, and a handler module registers its handlers
// when it loads.
const source = new URL("../src/", import.meta.url);
for (const file of readdirSync(source, { recursive: true, encoding: "utf8" })) {
  if (file.endsWith(".ts") && !file.startsWith("api/")) {
    await import(new URL(file, source).href);
  }
}

/** A row of a table: each table has the primary key `id`. */
type Row = { id: string } & Record<string, unknown>;

/** A patch of a row, or a function of the row that gives the patch, as `context.db` takes it. */
type Patch = Record<string, unknown> | ((row: Row) => Record<string, unknown>);

/**
 * Runs the registered handlers on simulated events with a store in memory that keeps the rules of
 * `context.db`: an insert of an existing primary key and an update of a missing row fail, and a
 * row that `find` returns is a copy.
 */
export function createTestIndexer() {
  const tables = new Map<PgTable, Map<string, Row>>();
  const rowsOf = (table: PgTable) => {
    const rows = tables.get(table) ?? new Map<string, Row>();
    tables.set(table, rows);
    return rows;
  };

  const db = {
    find: (table: PgTable, key: { id: string }) => {
      const row = rowsOf(table).get(key.id);
      return Promise.resolve(row === undefined ? null : { ...row });
    },
    insert: (table: PgTable) => ({
      values: (values: Row | Row[]) => {
        const insert = (onConflict: (row: Row) => Row) => {
          const rows = rowsOf(table);
          for (const value of Array.isArray(values) ? values : [values]) {
            const row = rows.get(value.id);
            rows.set(value.id, row === undefined ? { ...value } : onConflict(row));
          }
        };
        const conflict = (row: Row): Row => {
          throw new Error(`Primary key conflict on ${row.id}`);
        };
        return {
          onConflictDoNothing: () => Promise.resolve(insert((row) => row)),
          onConflictDoUpdate: (patch: Patch) =>
            Promise.resolve(insert((row) => ({ ...row, ...apply(patch, row) }))),
          then: (resolve: () => void, reject: (error: unknown) => void) => {
            try {
              insert(conflict);
              resolve();
            } catch (error) {
              reject(error);
            }
          },
        };
      },
    }),
    update: (table: PgTable, key: { id: string }) => ({
      set: (patch: Patch) => {
        const rows = rowsOf(table);
        const row = rows.get(key.id);
        if (row === undefined) {
          return Promise.reject(new Error(`No row ${key.id} to update`));
        }
        rows.set(key.id, { ...row, ...apply(patch, row) });
        return Promise.resolve();
      },
    }),
  };
  const context = { db, chain: { id: CHAIN_ID, name: "settlement" } };

  return {
    /** Runs the handler of each event in order. */
    async process(events: LocatedEvent[]): Promise<void> {
      for (const event of events) {
        const handler = handlers.get(`AnomaVerifier:${event.name}`);
        if (handler === undefined) {
          throw new Error(`No handler registers for AnomaVerifier:${event.name}`);
        }
        await handler({ event, context });
      }
    },

    /** The rows of `table`. */
    getAll<Table extends PgTable>(table: Table): Table["$inferSelect"][] {
      return [...rowsOf(table).values()] as Table["$inferSelect"][];
    },
  };
}

function apply(patch: Patch, row: Row): Record<string, unknown> {
  return typeof patch === "function" ? patch(row) : patch;
}

import { index, onchainEnum, onchainTable, relations } from "ponder";
import type { PgColumnsBuilders } from "ponder";

/** The columns of each table whose rows come from one event. */
function eventColumns(t: PgColumnsBuilders) {
  return {
    chainId: t.integer().notNull(),
    verifier: t.hex().notNull(),
    txHash: t.hex().notNull(),
    blockNumber: t.bigint().notNull(),
    logIndex: t.integer().notNull(),
    timestamp: t.bigint().notNull(),
  };
}

/** One call of `execute` on an AnomaVerifier. One EVM transaction can hold several calls. */
export const transaction = onchainTable(
  "transaction",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    actionDigest: t.hex().notNull(),
  }),
  (table) => ({
    actionDigestIndex: index().on(table.actionDigest),
    txHashIndex: index().on(table.txHash),
  })
);

/** One action: one compliance unit of 1 to 8 resources, of which at least one is consumed. */
export const action = onchainTable(
  "action",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    transactionId: t.text().notNull(),
  }),
  (table) => ({
    transactionIdIndex: index().on(table.transactionId),
    txHashIndex: index().on(table.txHash),
  })
);

/** A resource that an action consumes. */
export const consumedResource = onchainTable(
  "consumed_resource",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    actionId: t.text().notNull(),
    nullifier: t.hex().notNull(),
    /**
     * The logic ref of the resource if it has external calls, else null: the verifier emits zero
     * for a hidden logic ref.
     */
    logicRef: t.hex(),
    /**
     * The position of the resource among the consumed resources of its action. The nonces of the
     * created resources take the nullifiers in this order.
     */
    index: t.integer().notNull(),
  }),
  (table) => ({
    actionIdIndex: index().on(table.actionId),
    nullifierIndex: index().on(table.nullifier),
    logicRefIndex: index().on(table.logicRef),
    txHashIndex: index().on(table.txHash),
  })
);

/** A resource that an action creates. */
export const createdResource = onchainTable(
  "created_resource",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    actionId: t.text().notNull(),
    commitment: t.hex().notNull(),
    /** The position of the commitment in the commitment tree of the verifier. */
    commitmentLeafIndex: t.bigint().notNull(),
    /**
     * The logic ref of the resource if it has external calls, else null: the verifier emits zero
     * for a hidden logic ref.
     */
    logicRef: t.hex(),
    /**
     * The position of the resource among the created resources of its action, which its nonce
     * takes.
     */
    index: t.integer().notNull(),
  }),
  (table) => ({
    actionIdIndex: index().on(table.actionId),
    commitmentIndex: index().on(table.commitment),
    commitmentLeafIndexIndex: index().on(table.commitmentLeafIndex),
    logicRefIndex: index().on(table.logicRef),
    txHashIndex: index().on(table.txHash),
  })
);

export const payloadKind = onchainEnum("payload_kind", [
  "Resource",
  "Discovery",
  "External",
  "Application",
]);

/** A blob of a resource whose deletion criterion is `Never`. */
export const payload = onchainTable(
  "payload",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    kind: payloadKind("kind").notNull(),
    /** The nullifier of a consumed resource, or the commitment of a created resource. */
    tag: t.hex().notNull(),
    /** The position of the blob in its payload list. */
    index: t.bigint().notNull(),
    blob: t.hex().notNull(),
  }),
  (table) => ({
    tagIndex: index().on(table.tag),
    txHashIndex: index().on(table.txHash),
  })
);

export const forwarderCall = onchainTable(
  "forwarder_call",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    transactionId: t.text().notNull(),
    forwarder: t.hex().notNull(),
    input: t.hex().notNull(),
    output: t.hex().notNull(),
  }),
  (table) => ({
    transactionIdIndex: index().on(table.transactionId),
    forwarderIndex: index().on(table.forwarder),
    txHashIndex: index().on(table.txHash),
  })
);

/** A root of the commitment tree of a verifier, after its first `leafCount` commitments. */
export const commitmentTreeRoot = onchainTable(
  "commitment_tree_root",
  (t) => ({
    id: t.text().primaryKey(),
    ...eventColumns(t),
    root: t.hex().notNull(),
    leafCount: t.bigint().notNull(),
  }),
  (table) => ({
    rootIndex: index().on(table.root),
    txHashIndex: index().on(table.txHash),
  })
);

/** The commitment tree of a verifier. */
export const commitmentTree = onchainTable("commitment_tree", (t) => ({
  id: t.text().primaryKey(),
  chainId: t.integer().notNull(),
  verifier: t.hex().notNull(),
  leafCount: t.bigint().notNull(),
  latestRoot: t.hex().notNull(),
}));

/** The number of `execute` calls of a verifier that one EVM transaction finished so far. */
export const executeCount = onchainTable("execute_count", (t) => ({
  id: t.text().primaryKey(),
  count: t.integer().notNull(),
}));

export const transactionRelations = relations(transaction, ({ many }) => ({
  actions: many(action),
  forwarderCalls: many(forwarderCall),
}));

export const actionRelations = relations(action, ({ one, many }) => ({
  transaction: one(transaction, { fields: [action.transactionId], references: [transaction.id] }),
  consumed: many(consumedResource),
  created: many(createdResource),
}));

export const consumedResourceRelations = relations(consumedResource, ({ one }) => ({
  action: one(action, { fields: [consumedResource.actionId], references: [action.id] }),
}));

export const createdResourceRelations = relations(createdResource, ({ one }) => ({
  action: one(action, { fields: [createdResource.actionId], references: [action.id] }),
}));

export const forwarderCallRelations = relations(forwarderCall, ({ one }) => ({
  transaction: one(transaction, {
    fields: [forwarderCall.transactionId],
    references: [transaction.id],
  }),
}));

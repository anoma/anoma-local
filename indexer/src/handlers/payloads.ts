import { ponder } from "ponder:registry";
import { payload } from "ponder:schema";

import { eventId } from "./ids.js";
import { eventMetadata } from "./metadata.js";

const PAYLOAD_KINDS = {
  ResourcePayload: "Resource",
  DiscoveryPayload: "Discovery",
  ExternalPayload: "External",
  ApplicationPayload: "Application",
} as const satisfies Record<string, (typeof payload.$inferInsert)["kind"]>;

for (const [eventName, kind] of Object.entries(PAYLOAD_KINDS)) {
  ponder.on(
    `AnomaVerifier:${eventName as keyof typeof PAYLOAD_KINDS}`,
    async ({ event, context }) => {
      const metadata = eventMetadata(event, context.chain.id);
      await context.db.insert(payload).values({
        id: eventId(metadata),
        ...metadata,
        kind,
        tag: event.args.tag,
        index: event.args.index,
        blob: event.args.blob,
      });
    }
  );
}

import { Hono } from "hono";
import { db } from "ponder:api";
import schema from "ponder:schema";
import { client, graphql } from "ponder";

const app = new Hono();

app.use("/graphql", graphql({ db, schema }));
// SQL over HTTP for `@ponder/client`, with live queries over Server-Sent Events.
app.use("/sql/*", client({ db, schema }));

export default app;

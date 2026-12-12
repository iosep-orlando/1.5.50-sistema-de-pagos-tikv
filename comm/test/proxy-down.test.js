import assert from "node:assert/strict";
import { test } from "node:test";

import { start } from "../src/server.js";

test("si la API está caída, /rpc responde 502 con un error JSON-RPC", async () => {
  const { server, stop } = await start({ port: 0, apiUrl: "http://127.0.0.1:9" });
  const r = await fetch(`http://127.0.0.1:${server.address().port}/rpc`, { method: "POST", body: "{}" });
  assert.equal(r.status, 502);
  assert.equal((await r.json()).error.code, -32603);
  await stop();
});

// Comm server: Express + WebSocket en :4000.
//   PORT=4000  API_URL=http://localhost:8545  WEB_DIR=../web/out  MOBILE_DIR=../mobile/build/web  npm start

import { existsSync } from "node:fs";
import http from "node:http";
import { fileURLToPath, pathToFileURL } from "node:url";

import { createApp } from "./app.js";
import { attachRelay } from "./relay.js";

export function start({ port = 4000, ...opts } = {}) {
  const server = http.createServer(createApp(opts));
  const relay = attachRelay(server, { log: opts.log });
  const stop = async () => {
    await relay.close();
    await new Promise((r) => server.close(r));
  };
  return new Promise((resolve) => server.listen(port, () => resolve({ server, relay, stop })));
}

function built(rel) {
  const dir = fileURLToPath(new URL(rel, import.meta.url));
  return existsSync(dir) ? dir : undefined;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const port = Number(process.env.PORT ?? 4000);
  const { stop } = await start({
    port,
    // Por defecto, lo que deja cada proyecto al compilar en este mismo repo (si existe).
    apiUrl: process.env.API_URL ?? "http://127.0.0.1:8545",
    webDir: process.env.WEB_DIR ?? built("../../web/out"),
    mobileDir: process.env.MOBILE_DIR ?? built("../../mobile/build/web"),
    log: (m) => console.log(m),
  });
  console.log(`comm server en http://localhost:${port} (WebSocket en /ws)`);
  process.on("SIGTERM", () => stop().then(() => process.exit(0)));
}


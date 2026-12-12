// HTTP: salud, códigos de sala y, en producción, la web, la app móvil (Flutter web)
// y un pasamanos hacia la API, todo en un único puerto.

import fs from "node:fs";
import path from "node:path";

import express from "express";

import { newRoomCode } from "./protocol.js";

export function createApp({ apiUrl, webDir, mobileDir } = {}) {
  const app = express();
  app.disable("x-powered-by");

  app.get("/health", (_req, res) => res.send("ok"));
  app.get("/rooms/new", (_req, res) => res.json({ room: newRoomCode() }));

  // POST /rpc → API Rust. Así el navegador habla con un solo origen y no hace falta exponer :8545.
  if (apiUrl) {
    app.post("/rpc", express.raw({ type: "*/*", limit: "64kb" }), async (req, res) => {
      try {
        const upstream = await fetch(apiUrl, { method: "POST", headers: { "content-type": "application/json" }, body: req.body });
        res.status(upstream.status).type("application/json").send(Buffer.from(await upstream.arrayBuffer()));
      } catch {
        res.status(502).json({ jsonrpc: "2.0", id: null, error: { code: -32603, message: "la API no responde" } });
      }
    });
  }

  const serve = (prefix, dir) => {
    if (!dir || !fs.existsSync(dir)) return;
    app.use(prefix, express.static(dir, { maxAge: "5m" }));
    // Las rutas del cliente (p. ej. /mobile/?room=…) caen en su index.html.
    app.get(`${prefix === "/" ? "" : prefix}/{*rest}`, (_req, res) => res.sendFile(path.join(dir, "index.html")));
  };
  serve("/mobile", mobileDir);
  serve("/", webDir);
  return app;
}

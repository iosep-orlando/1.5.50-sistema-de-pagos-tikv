import assert from "node:assert/strict";
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";

import WebSocket from "ws";

import { start } from "../src/server.js";
import { newRoomCode, parseMessage } from "../src/protocol.js";

let base, wsUrl, server, stop, fakeApi, webDir;

before(async () => {
  // API falsa para probar el pasamanos /rpc.
  fakeApi = http.createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => res.end(JSON.stringify({ jsonrpc: "2.0", id: 1, result: { eco: JSON.parse(body).method } })));
  });
  await new Promise((r) => fakeApi.listen(0, r));
  webDir = fs.mkdtempSync(path.join(os.tmpdir(), "web-"));
  fs.writeFileSync(path.join(webDir, "index.html"), "<h1>web</h1>");
  ({ server, stop } = await start({ port: 0, apiUrl: `http://127.0.0.1:${fakeApi.address().port}`, webDir }));
  base = `http://127.0.0.1:${server.address().port}`;
  wsUrl = base.replace("http", "ws") + "/ws";
});
after(async () => {
  await stop();
  fakeApi.close();
  fs.rmSync(webDir, { recursive: true, force: true });
});

/** Cliente de prueba: guarda los mensajes y permite esperar el próximo de un tipo. */
async function client(room, role) {
  const ws = new WebSocket(wsUrl);
  const inbox = [];
  const waiters = [];
  ws.on("message", (d) => {
    const m = JSON.parse(d);
    const i = waiters.findIndex((w) => w.type === m.type);
    if (i >= 0) waiters.splice(i, 1)[0].resolve(m);
    else inbox.push(m);
  });
  await new Promise((r) => ws.on("open", r));
  const next = (type) => {
    const i = inbox.findIndex((m) => m.type === type);
    if (i >= 0) return Promise.resolve(inbox.splice(i, 1)[0]);
    return new Promise((resolve, reject) => {
      waiters.push({ type, resolve });
      setTimeout(() => reject(new Error(`no llegó ${type}`)), 2000);
    });
  };
  const send = (m) => ws.send(typeof m === "string" ? m : JSON.stringify(m));
  if (room) {
    send({ type: "join", room, role });
    await next("joined");
  }
  return { ws, next, send, inbox };
}

const request = { hash: `0x${"ab".repeat(32)}`, from: `0x${"11".repeat(20)}`, to: `0x${"22".repeat(20)}`, value: "150", createdAt: 1 };

test("pedido de la web llega al móvil y la respuesta vuelve a la web", async () => {
  const web = await client("ABC123", "web");
  const mobile = await client("ABC123", "mobile");
  assert.deepEqual((await web.next("presence")).peers, { web: 1, mobile: 1 }, "la web se entera de que llegó el móvil");

  web.send({ type: "approval_request", request });
  const got = await mobile.next("approval_request");
  assert.deepEqual(got.request, request);

  mobile.send({ type: "approval_response", hash: request.hash, approved: true });
  assert.deepEqual(await web.next("approval_response"), { type: "approval_response", hash: request.hash, approved: true });
  web.ws.close();
  mobile.ws.close();
});

test("las salas están aisladas y el código no distingue mayúsculas", async () => {
  const web = await client("ZZZ999", "web");
  const intruso = await client("YYY888", "mobile");
  const mobile = await client("zzz999", "mobile");
  web.send({ type: "approval_request", request });
  await mobile.next("approval_request");
  await new Promise((r) => setTimeout(r, 100));
  assert.equal(intruso.inbox.filter((m) => m.type === "approval_request").length, 0);
  [web, intruso, mobile].forEach((c) => c.ws.close());
});

test("sin móvil conectado, la web recibe un aviso", async () => {
  const web = await client("SOLO11", "web");
  web.send({ type: "approval_request", request });
  assert.match((await web.next("error")).message, /ningún móvil/);
  web.ws.close();
});

test("roles y mensajes inválidos", async () => {
  const c = await client();
  c.send("no es json");
  assert.match((await c.next("error")).message, /JSON/);
  c.send({ type: "approval_request", request });
  assert.match((await c.next("error")).message, /solo la web/);
  c.send({ type: "join", room: "x", role: "web" });
  assert.match((await c.next("error")).message, /6 letras/);
  c.send({ type: "join", room: "AAAAAA", role: "admin" });
  assert.match((await c.next("error")).message, /role/);
  c.send({ type: "join", room: "AAAAAA", role: "mobile" });
  await c.next("joined");
  c.send({ type: "approval_request", request });
  assert.match((await c.next("error")).message, /solo la web/, "el móvil no puede pedir");
  c.send({ type: "approval_response", hash: "0x12", approved: true });
  assert.match((await c.next("error")).message, /hash/);
  c.send({ type: "approval_response", hash: request.hash, approved: "sí" });
  assert.match((await c.next("error")).message, /true o false/);
  c.send({ type: "otra_cosa" });
  assert.match((await c.next("error")).message, /desconocido/);
  c.ws.close();
});

test("validación del pedido: solo campos conocidos y bien formados", () => {
  const parsed = parseMessage(JSON.stringify({ type: "approval_request", request: { ...request, extra: "<script>" } }), "web");
  assert.equal(parsed.request.extra, undefined);
  assert.throws(() => parseMessage(JSON.stringify({ type: "approval_request", request: { ...request, value: "1e9" } }), "web"), /entero/);
  assert.throws(() => parseMessage(JSON.stringify({ type: "approval_request", request: { ...request, to: "nadie" } }), "web"), /from\/to/);
  assert.throws(() => parseMessage("null", "web"), /objeto/);
});

test("al irse alguien, los demás reciben la presencia nueva", async () => {
  const web = await client("PRES01", "web");
  const mobile = await client("PRES01", "mobile");
  await web.next("presence");
  mobile.ws.close();
  assert.deepEqual((await web.next("presence")).peers, { web: 1, mobile: 0 });
  web.ws.close();
});

test("HTTP: salud, código de sala nuevo, pasamanos a la API y archivos de la web", async () => {
  assert.equal(await (await fetch(`${base}/health`)).text(), "ok");
  const { room } = await (await fetch(`${base}/rooms/new`)).json();
  assert.match(room, /^[A-HJ-NP-Z2-9]{6}$/);
  const rpc = await fetch(`${base}/rpc`, { method: "POST", body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "eth_chainId" }) });
  assert.deepEqual((await rpc.json()).result, { eco: "eth_chainId" });
  assert.match(await (await fetch(`${base}/`)).text(), /web/);
  assert.match(await (await fetch(`${base}/cualquier/ruta`)).text(), /web/, "las rutas del cliente caen en index.html");
});

test("códigos de sala sin caracteres confusos", () => {
  let i = 0;
  const seq = [0, 0.99, 0.5, 0.1, 0.7, 0.3];
  assert.equal(newRoomCode(() => seq[i++]).length, 6);
  for (let k = 0; k < 200; k++) assert.doesNotMatch(newRoomCode(), /[01IO]/);
});

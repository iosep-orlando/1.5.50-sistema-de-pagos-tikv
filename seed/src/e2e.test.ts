// Prueba de punta a punta: API + TiKV + servidor de mensajes, haciendo de web y de móvil.
// Solo corre si se le da dónde está todo (en CI, contra el docker compose de producción):
//
//   E2E_RPC=http://localhost:8080/rpc E2E_WS=ws://localhost:8080/ws npm run test:e2e

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Hex } from "viem";

import { PaymentClient, deriveAccount, signApproval } from "./sdk.js";

const RPC = process.env.E2E_RPC;
const WS = process.env.E2E_WS;
const skip = !RPC || !WS ? "falta E2E_RPC / E2E_WS" : false;

type Msg = Record<string, unknown> & { type: string };

/** Cliente WebSocket mínimo con una cola de mensajes para poder esperar el siguiente. */
async function peer(room: string, role: "web" | "mobile") {
  const ws = new WebSocket(WS!);
  const inbox: Msg[] = [];
  const waiting: ((m: Msg) => void)[] = [];
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(String(e.data)) as Msg;
    const w = waiting.shift();
    if (w) w(m);
    else inbox.push(m);
  });
  await new Promise((ok, fail) => {
    ws.addEventListener("open", ok, { once: true });
    ws.addEventListener("error", fail, { once: true });
  });
  ws.send(JSON.stringify({ type: "join", room, role }));
  const next = (type: string, ms = 5000): Promise<Msg> =>
    new Promise((ok, fail) => {
      const timer = setTimeout(() => fail(new Error(`no llegó ${type}`)), ms);
      const take = (m: Msg) => {
        if (m.type === type) {
          clearTimeout(timer);
          ok(m);
        } else waiting.unshift(take);
      };
      const i = inbox.findIndex((m) => m.type === type);
      if (i >= 0) {
        clearTimeout(timer);
        ok(inbox.splice(i, 1)[0]);
      } else waiting.push(take);
    });
  return { send: (m: Msg) => ws.send(JSON.stringify(m)), next, close: () => ws.close() };
}

async function oneRound(approved: boolean, fromIndex: number) {
  const api = new PaymentClient(RPC!);
  const from = deriveAccount(fromIndex);
  const to = deriveAccount(fromIndex + 1).address as Hex;
  const room = `E2E${fromIndex}${approved ? "OK" : "NO"}`.slice(0, 6).toUpperCase().padEnd(6, "X");
  const before = await api.getAccount(from.address);
  if (before.pending) await api.cancel(before.pending, await signApproval(from, "cancel", before.pending));

  const web = await peer(room, "web");
  const mobile = await peer(room, "mobile");
  await web.next("joined");
  await mobile.next("joined");

  // 1. La web firma y envía: queda pendiente.
  const hash = await api.send(from, to, 7n);
  assert.equal((await api.getTransaction(hash))?.status, "pending");

  // 2. Pide aprobación por el servidor de mensajes y el móvil la recibe.
  web.send({ type: "approval_request", request: { hash, from: from.address, to, value: "7", createdAt: Date.now() } });
  const req = await mobile.next("approval_request");
  assert.equal((req.request as { hash: string }).hash, hash);

  // 3. El móvil responde y la web se entera.
  mobile.send({ type: "approval_response", hash, approved });
  const res = await web.next("approval_response");
  assert.equal(res.approved, approved);

  // 4. La web confirma o cancela firmando, y la API lo refleja.
  const action = approved ? "confirm" : "cancel";
  const sig = await signApproval(from, action, hash);
  const tx = approved ? await api.confirm(hash, sig) : await api.cancel(hash, sig);
  assert.equal(tx.status, approved ? "confirmed" : "cancelled");

  const after = await api.getAccount(from.address);
  const spent = BigInt(before.balance) - BigInt(after.balance);
  assert.equal(spent, approved ? 7n : 0n, "el saldo solo baja si se aprobó");
  assert.equal(after.pending ?? null, null);
  web.close();
  mobile.close();
}

test("aprobar desde el móvil confirma la transferencia", { skip }, () => oneRound(true, 2));
test("rechazar desde el móvil la cancela sin mover saldo", { skip }, () => oneRound(false, 5));

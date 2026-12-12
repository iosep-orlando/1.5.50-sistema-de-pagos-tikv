import assert from "node:assert/strict";
import { test } from "node:test";

import { endpointsFor, newRoomCode } from "./config";
import { flowReducer, initialFlow, isFinal, steps, type FlowState } from "./flow";
import { amount, parseAmount, shortHash, timeAgo } from "./format";
import { laneOf, layoutTangle } from "./tangleLayout";
import type { Transaction } from "./sdk";

const H = (n: number) => `0x${n.toString(16).padStart(64, "0")}` as `0x${string}`;
const A = `0x${"22".repeat(20)}` as const;

test("aprobada en el móvil: firmar → pendiente → confirmar", () => {
  let s = flowReducer(initialFlow, { type: "start", to: A, value: "10" });
  assert.equal(s.phase, "signing");
  s = flowReducer(s, { type: "sent", hash: H(1) });
  assert.equal(s.phase, "waiting");
  s = flowReducer(s, { type: "notified" });
  assert.equal(s.mobileNotified, true);
  s = flowReducer(s, { type: "mobile_answer", hash: H(1), approved: true });
  assert.equal(s.phase, "confirming");
  s = flowReducer(s, { type: "settled", status: "confirmed" });
  assert.equal(s.phase, "confirmed");
  assert.ok(isFinal(s.phase));
  assert.deepEqual(steps(s).map((x) => x.state), ["done", "done", "done", "done"]);
});

test("rechazo en el móvil o cancelación desde la web", () => {
  const waiting: FlowState = { phase: "waiting", hash: H(2), to: A, value: "5" };
  const rejected = flowReducer(waiting, { type: "mobile_answer", hash: H(2), approved: false });
  assert.deepEqual([rejected.phase, rejected.decidedBy], ["cancelling", "mobile"]);
  assert.equal(steps(flowReducer(rejected, { type: "settled", status: "cancelled" }))[2].label, "Rechazada en el móvil");
  const byWeb = flowReducer(waiting, { type: "cancel" });
  assert.equal(byWeb.decidedBy, "web");
  assert.equal(steps(byWeb)[2].state, "bad");
});

test("respuestas viejas, de otra transacción o fuera de tiempo se ignoran", () => {
  const waiting: FlowState = { phase: "waiting", hash: H(3) };
  assert.equal(flowReducer(waiting, { type: "mobile_answer", hash: H(4), approved: true }), waiting);
  assert.equal(flowReducer(initialFlow, { type: "mobile_answer", hash: H(3), approved: true }), initialFlow);
  assert.equal(flowReducer(initialFlow, { type: "settled", status: "confirmed" }), initialFlow);
  assert.equal(flowReducer(initialFlow, { type: "cancel" }), initialFlow);
  const signing = flowReducer(initialFlow, { type: "start", to: A, value: "1" });
  assert.equal(flowReducer(signing, { type: "start", to: A, value: "2" }), signing, "no se pisa un envío en curso");
  assert.equal(flowReducer(waiting, { type: "error", message: "x" }).phase, "failed");
  assert.equal(flowReducer(waiting, { type: "reset" }), initialFlow);
  const resumed = flowReducer(initialFlow, { type: "resume", hash: H(9), to: A, value: "7" });
  assert.deepEqual([resumed.phase, resumed.hash, resumed.mobileNotified], ["waiting", H(9), undefined], "retomar vuelve a avisar al móvil");
  assert.equal(flowReducer(waiting, { type: "resume", hash: H(9), to: A, value: "7" }), waiting, "no pisa una en curso");
  // La comparación de hashes no distingue mayúsculas.
  const upper = flowReducer({ phase: "waiting", hash: `0x${"AB".repeat(32)}` }, { type: "mobile_answer", hash: `0x${"ab".repeat(32)}`, approved: true });
  assert.equal(upper.phase, "confirming");
});

test("layout: carriles fijos por hash, aristas a los padres y padres fuera de la ventana", () => {
  const tx = (n: number, parents: [number, number], extra: Partial<Transaction> = {}): Transaction => ({
    hash: H(n), from: A, to: A, value: "1", nonce: H(0), parents: [H(parents[0]), H(parents[1])], timestamp: n,
    status: "confirmed", receivedAt: n, settledAt: n, approvals: 0, genesis: false, ...extra,
  });
  const txs = [tx(1, [0, 0], { genesis: true, approvals: 1 }), tx(2, [0, 0], { genesis: true, approvals: 1 }), tx(3, [1, 2]), tx(4, [3, 99], { status: "pending" })];
  const l = layoutTangle(txs, { lanes: 4 });
  assert.equal(l.nodes.length, 4);
  assert.deepEqual(l.nodes.map((n) => n.tip), [false, false, true, false], "solo la confirmada sin aprobaciones es tip");
  assert.equal(l.edges.length, 4, "2 de tx3 + 2 de tx4; los génesis no tienen padres");
  assert.equal(l.edges.filter((e) => e.offscreen).length, 1, "el padre 99 no está en la ventana");
  assert.equal(l.nodes[2].y, 24 + laneOf(H(3), 4) * 34);
  // Agregar una transacción no mueve el carril de las anteriores.
  const more = layoutTangle([...txs, tx(5, [3, 4])], { lanes: 4 });
  assert.equal(more.nodes.find((n) => n.hash === H(3))!.y, l.nodes[2].y);
  assert.equal(layoutTangle(txs, { max: 2 }).nodes.length, 2, "solo las más nuevas");
  assert.equal(layoutTangle([]).nodes.length, 0);
});

test("formatos", () => {
  assert.equal(amount("1234567"), "1.234.567");
  assert.equal(amount(5n), "5");
  assert.equal(shortHash(H(255)), "0x0000…00ff");
  assert.equal(shortHash("0xabc"), "0xabc");
  assert.equal(timeAgo(1000, 3000), "recién");
  assert.equal(timeAgo(0, 90_000), "hace 2 min");
  assert.equal(timeAgo(0, 3 * 3600_000), "hace 3 h");
  assert.equal(timeAgo(0, 3 * 86_400_000), "hace 3 d");
  assert.equal(parseAmount("1.500"), 1500n);
  assert.equal(parseAmount(" 20 "), 20n);
  for (const bad of ["", "0", "-3", "1,5", "abc"]) assert.equal(parseAmount(bad), null, bad);
});

test("direcciones: en desarrollo directo a :8545 y :4000; en producción, mismo origen", () => {
  const dev = endpointsFor({ protocol: "http:", hostname: "localhost", port: "3000", host: "localhost:3000", origin: "http://localhost:3000" });
  assert.deepEqual(dev, { rpc: "http://localhost:8545", ws: "ws://localhost:4000/ws", mobile: "http://localhost:4000/mobile/" });
  const prod = endpointsFor({ protocol: "https:", hostname: "trama.example", port: "", host: "trama.example", origin: "https://trama.example" });
  assert.deepEqual(prod, { rpc: "https://trama.example/rpc", ws: "wss://trama.example/ws", mobile: "https://trama.example/mobile/" });
  assert.equal(endpointsFor({ protocol: "http:", hostname: "h", port: "3000", host: "h:3000", origin: "http://h:3000" }, { rpc: "http://x/rpc" }).rpc, "http://x/rpc");
  assert.match(newRoomCode(), /^[A-HJ-NP-Z2-9]{6}$/);
});

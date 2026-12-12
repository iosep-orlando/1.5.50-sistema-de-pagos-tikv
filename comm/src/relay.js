// Relay sin estado: solo sabe qué conexión está en qué sala. No guarda pedidos;
// si el móvil se conecta tarde, la web reenvía lo pendiente al ver el aviso de presencia.

import { WebSocketServer } from "ws";

import { ProtocolError, parseMessage } from "./protocol.js";

const MAX_MESSAGE_BYTES = 8 * 1024;
const MAX_PER_ROOM = 20;

export function attachRelay(httpServer, { path = "/ws", heartbeatMs = 30_000, log = () => {} } = {}) {
  const wss = new WebSocketServer({ server: httpServer, path, maxPayload: MAX_MESSAGE_BYTES });
  /** sala → Set<ws> */
  const rooms = new Map();

  const peersOf = (room) => {
    const peers = { web: 0, mobile: 0 };
    for (const c of rooms.get(room) ?? []) peers[c.role]++;
    return peers;
  };
  const send = (ws, msg) => ws.readyState === ws.OPEN && ws.send(JSON.stringify(msg));
  const broadcast = (room, msg, role, except) => {
    let n = 0;
    for (const c of rooms.get(room) ?? []) if (c !== except && (!role || c.role === role)) n += send(c, msg) ? 1 : 0;
    return n;
  };
  const leave = (ws) => {
    const set = ws.room && rooms.get(ws.room);
    if (!set) return;
    set.delete(ws);
    if (set.size === 0) rooms.delete(ws.room);
    else broadcast(ws.room, { type: "presence", room: ws.room, peers: peersOf(ws.room) });
  };

  wss.on("connection", (ws) => {
    ws.alive = true;
    ws.on("pong", () => (ws.alive = true));
    ws.on("message", (data) => {
      let msg;
      try {
        msg = parseMessage(data.toString(), ws.role);
        if (msg.type !== "join" && !ws.room) throw new ProtocolError("primero hay que unirse a una sala (join)");
      } catch (e) {
        return send(ws, { type: "error", message: e instanceof ProtocolError ? e.message : "mensaje inválido" });
      }
      if (msg.type === "join") {
        leave(ws);
        const set = rooms.get(msg.room) ?? new Set();
        if (set.size >= MAX_PER_ROOM) return send(ws, { type: "error", message: "la sala está llena" });
        set.add(ws);
        rooms.set(msg.room, set);
        Object.assign(ws, { room: msg.room, role: msg.role });
        send(ws, { type: "joined", room: msg.room, role: msg.role, peers: peersOf(msg.room) });
        broadcast(msg.room, { type: "presence", room: msg.room, peers: peersOf(msg.room) }, null, ws);
        log(`sala ${msg.room}: entra ${msg.role}`);
      } else if (msg.type === "approval_request") {
        const delivered = broadcast(ws.room, msg, "mobile");
        log(`sala ${ws.room}: pedido ${msg.request.hash.slice(0, 10)}… a ${delivered} móvil(es)`);
        if (delivered === 0) send(ws, { type: "error", message: "no hay ningún móvil conectado a esta sala" });
      } else {
        broadcast(ws.room, msg, "web");
        log(`sala ${ws.room}: ${msg.approved ? "aprobado" : "rechazado"} ${msg.hash.slice(0, 10)}…`);
      }
    });
    ws.on("close", () => leave(ws));
  });

  // Conexiones muertas (el celular se quedó sin señal): se detectan con ping/pong.
  const timer = setInterval(() => {
    for (const ws of wss.clients) {
      if (!ws.alive) {
        ws.terminate();
        continue;
      }
      ws.alive = false;
      ws.ping();
    }
  }, heartbeatMs);
  timer.unref(); // no mantiene vivo el proceso por sí solo
  wss.on("close", () => clearInterval(timer));

  /** Corta los WebSocket abiertos: sin esto, el servidor HTTP nunca termina de cerrar. */
  const close = () => {
    for (const ws of wss.clients) ws.terminate();
    return new Promise((r) => wss.close(r));
  };
  return { wss, rooms, peersOf, close };
}

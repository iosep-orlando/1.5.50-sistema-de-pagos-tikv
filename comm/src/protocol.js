// Mensajes entre la web y el móvil. Todo es JSON y lleva un `type`.
//
//   web/móvil → servidor   { type: "join", room: "K7Q2XM", role: "web" | "mobile" }
//   web       → servidor   { type: "approval_request", request: { hash, from, to, value, createdAt } }
//   móvil     → servidor   { type: "approval_response", hash, approved: true | false }
//   servidor  → todos      { type: "joined" | "presence", room, peers: { web, mobile } }
//   servidor  → móvil      { type: "approval_request", request }
//   servidor  → web        { type: "approval_response", hash, approved }
//   servidor  → quien falló { type: "error", message }

export const ROOM_RE = /^[A-Z0-9]{6}$/;
const HASH_RE = /^0x[0-9a-fA-F]{64}$/;
const ADDRESS_RE = /^0x[0-9a-fA-F]{40}$/;

export class ProtocolError extends Error {}

/** Valida un mensaje entrante y devuelve solo los campos conocidos (nada se reenvía tal cual). */
export function parseMessage(raw, role) {
  let msg;
  try {
    msg = JSON.parse(raw);
  } catch {
    throw new ProtocolError("el mensaje no es JSON");
  }
  if (!msg || typeof msg !== "object") throw new ProtocolError("el mensaje tiene que ser un objeto");

  switch (msg.type) {
    case "join": {
      const room = String(msg.room ?? "").toUpperCase();
      if (!ROOM_RE.test(room)) throw new ProtocolError("la sala son 6 letras o números");
      if (msg.role !== "web" && msg.role !== "mobile") throw new ProtocolError('role tiene que ser "web" o "mobile"');
      return { type: "join", room, role: msg.role };
    }
    case "approval_request": {
      if (role !== "web") throw new ProtocolError("solo la web pide aprobaciones");
      const r = msg.request ?? {};
      if (!HASH_RE.test(r.hash ?? "")) throw new ProtocolError("request.hash inválido");
      if (!ADDRESS_RE.test(r.from ?? "") || !ADDRESS_RE.test(r.to ?? "")) throw new ProtocolError("request.from/to inválidos");
      if (!/^[0-9]{1,39}$/.test(String(r.value ?? ""))) throw new ProtocolError("request.value tiene que ser un entero en texto");
      return {
        type: "approval_request",
        request: { hash: r.hash, from: r.from, to: r.to, value: String(r.value), createdAt: Number(r.createdAt) || Date.now() },
      };
    }
    case "approval_response": {
      if (role !== "mobile") throw new ProtocolError("solo el móvil responde aprobaciones");
      if (!HASH_RE.test(msg.hash ?? "")) throw new ProtocolError("hash inválido");
      if (typeof msg.approved !== "boolean") throw new ProtocolError("approved tiene que ser true o false");
      return { type: "approval_response", hash: msg.hash, approved: msg.approved };
    }
    default:
      throw new ProtocolError(`tipo de mensaje desconocido: ${msg.type}`);
  }
}

/** Código de sala al azar, sin letras que se confunden (0/O, 1/I). */
export function newRoomCode(random = Math.random) {
  const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  return Array.from({ length: 6 }, () => alphabet[Math.floor(random() * alphabet.length)]).join("");
}

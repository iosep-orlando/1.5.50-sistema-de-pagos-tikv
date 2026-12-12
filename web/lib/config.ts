// Direcciones de la API, del relay WebSocket y de la app móvil.
//
// En desarrollo (web en :3000) se habla directo con la API (:8545) y el comm server (:4000).
// En producción todo pasa por el comm server, en el mismo origen: /rpc, /ws y /mobile/.
// Cualquiera se puede fijar con NEXT_PUBLIC_RPC_URL, NEXT_PUBLIC_COMM_WS y NEXT_PUBLIC_MOBILE_URL.

export interface Endpoints {
  rpc: string;
  ws: string;
  mobile: string;
}

export function endpointsFor(loc: { protocol: string; hostname: string; port: string; host: string; origin: string }, env: Partial<Endpoints> = {}): Endpoints {
  const dev = loc.port === "3000";
  const wsProto = loc.protocol === "https:" ? "wss" : "ws";
  return {
    rpc: env.rpc || (dev ? `http://${loc.hostname}:8545` : `${loc.origin}/rpc`),
    ws: env.ws || (dev ? `ws://${loc.hostname}:4000/ws` : `${wsProto}://${loc.host}/ws`),
    mobile: env.mobile || (dev ? `http://${loc.hostname}:4000/mobile/` : `${loc.origin}/mobile/`),
  };
}

export function endpoints(): Endpoints {
  return endpointsFor(window.location, {
    rpc: process.env.NEXT_PUBLIC_RPC_URL,
    ws: process.env.NEXT_PUBLIC_COMM_WS,
    mobile: process.env.NEXT_PUBLIC_MOBILE_URL,
  });
}

/** Código de sala: 6 caracteres sin los que se confunden (0/O, 1/I). */
export function newRoomCode(random = Math.random): string {
  const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  return Array.from({ length: 6 }, () => alphabet[Math.floor(random() * alphabet.length)]).join("");
}

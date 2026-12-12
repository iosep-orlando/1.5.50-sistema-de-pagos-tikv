// El recorrido de una transferencia, como máquina de estados (sin React, testeable).
//
//   idle → signing → waiting (pendiente en la API, esperando al móvil)
//        → confirming → confirmed
//        → cancelling → cancelled          (el móvil rechazó, o la web canceló)
//   cualquier paso → failed (con el mensaje del error)

export type Phase = "idle" | "signing" | "waiting" | "confirming" | "confirmed" | "cancelling" | "cancelled" | "failed";

export interface FlowState {
  phase: Phase;
  hash?: `0x${string}`;
  to?: `0x${string}`;
  value?: string;
  mobileNotified?: boolean;
  error?: string;
  /** Quién decidió: el móvil o la propia web (botón cancelar). */
  decidedBy?: "mobile" | "web";
}

export type FlowEvent =
  | { type: "start"; to: `0x${string}`; value: string }
  | { type: "sent"; hash: `0x${string}` }
  | { type: "resume"; hash: `0x${string}`; to: `0x${string}`; value: string }
  | { type: "notified" }
  | { type: "mobile_answer"; hash: `0x${string}`; approved: boolean }
  | { type: "cancel" }
  | { type: "settled"; status: "confirmed" | "cancelled" }
  | { type: "error"; message: string }
  | { type: "reset" };

export const initialFlow: FlowState = { phase: "idle" };

export function flowReducer(state: FlowState, ev: FlowEvent): FlowState {
  switch (ev.type) {
    case "start":
      return state.phase === "idle" || isFinal(state.phase) ? { phase: "signing", to: ev.to, value: ev.value } : state;
    case "sent":
      return state.phase === "signing" ? { ...state, phase: "waiting", hash: ev.hash } : state;
    case "resume":
      // Una pendiente de otra sesión (se cerró la pestaña): se vuelve a esperar al móvil.
      return state.phase === "idle" || isFinal(state.phase) ? { phase: "waiting", hash: ev.hash, to: ev.to, value: ev.value } : state;
    case "notified":
      return state.phase === "waiting" ? { ...state, mobileNotified: true } : state;
    case "mobile_answer":
      // Respuestas viejas o de otra transacción se ignoran.
      if (state.phase !== "waiting" || ev.hash.toLowerCase() !== state.hash?.toLowerCase()) return state;
      return { ...state, phase: ev.approved ? "confirming" : "cancelling", decidedBy: "mobile" };
    case "cancel":
      return state.phase === "waiting" ? { ...state, phase: "cancelling", decidedBy: "web" } : state;
    case "settled":
      if (state.phase !== "confirming" && state.phase !== "cancelling") return state;
      return { ...state, phase: ev.status };
    case "error":
      return { ...state, phase: "failed", error: ev.message };
    case "reset":
      return initialFlow;
  }
}

export function isFinal(p: Phase): boolean {
  return p === "confirmed" || p === "cancelled" || p === "failed";
}

/** Los pasos que muestra la web, con su estado visual. */
export function steps(s: FlowState): { label: string; state: "done" | "active" | "todo" | "bad" }[] {
  const order: Phase[] = ["signing", "waiting", "confirming", "confirmed"];
  const reached = (p: Phase) => {
    const idx = order.indexOf(s.phase === "cancelling" || s.phase === "cancelled" ? "confirming" : s.phase);
    return order.indexOf(p) < idx || (s.phase === "confirmed" && p === "confirmed");
  };
  const rejected = s.phase === "cancelling" || s.phase === "cancelled";
  return [
    { label: "Firmada en este navegador", state: s.phase === "signing" ? "active" : reached("signing") ? "done" : "todo" },
    { label: "Pendiente en la API, esperando al móvil", state: s.phase === "waiting" ? "active" : reached("waiting") ? "done" : "todo" },
    {
      label: rejected ? (s.decidedBy === "web" ? "Cancelada desde la web" : "Rechazada en el móvil") : "Aprobada en el móvil",
      state: rejected ? "bad" : s.phase === "confirming" ? "active" : reached("confirming") ? "done" : "todo",
    },
    {
      label: rejected ? "Cancelada: el saldo no se movió" : "Confirmada en el TANGLE",
      state: s.phase === "confirmed" ? "done" : rejected ? (s.phase === "cancelled" ? "bad" : "active") : s.phase === "confirming" ? "active" : "todo",
    },
  ];
}

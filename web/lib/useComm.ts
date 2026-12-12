"use client";
// Conexión con el comm server: se une a la sala como "web", avisa cuántos móviles hay
// y entrega las respuestas del móvil. Se reconecta sola si se corta.

import { useCallback, useEffect, useRef, useState } from "react";

export interface Peers {
  web: number;
  mobile: number;
}

export interface ApprovalRequest {
  hash: string;
  from: string;
  to: string;
  value: string;
  createdAt: number;
}

export function useComm(wsUrl: string | null, room: string, onAnswer: (hash: `0x${string}`, approved: boolean) => void) {
  const [status, setStatus] = useState<"connecting" | "open" | "closed">("connecting");
  const [peers, setPeers] = useState<Peers>({ web: 0, mobile: 0 });
  const [notice, setNotice] = useState<string | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const answerRef = useRef(onAnswer);
  answerRef.current = onAnswer;

  useEffect(() => {
    if (!wsUrl) return;
    let stopped = false;
    let retry = 500;
    let timer: ReturnType<typeof setTimeout>;
    const connect = () => {
      setStatus("connecting");
      const ws = new WebSocket(wsUrl);
      wsRef.current = ws;
      ws.onopen = () => {
        retry = 500;
        setStatus("open");
        ws.send(JSON.stringify({ type: "join", room, role: "web" }));
      };
      ws.onmessage = (e) => {
        const m = JSON.parse(e.data);
        if (m.type === "joined" || m.type === "presence") {
          setPeers(m.peers);
          // Un aviso como "no hay ningún móvil" deja de valer apenas entra uno.
          if (m.peers.mobile > 0) setNotice(null);
        }
        else if (m.type === "approval_response") answerRef.current(m.hash, m.approved);
        else if (m.type === "error") setNotice(m.message);
      };
      ws.onclose = () => {
        if (stopped) return;
        setStatus("closed");
        setPeers({ web: 0, mobile: 0 });
        timer = setTimeout(connect, retry);
        retry = Math.min(retry * 2, 8000);
      };
    };
    connect();
    return () => {
      stopped = true;
      clearTimeout(timer);
      wsRef.current?.close();
    };
  }, [wsUrl, room]);

  /** Manda el pedido al móvil. false si no hay conexión con el comm server. */
  const request = useCallback((req: ApprovalRequest) => {
    const ws = wsRef.current;
    if (!ws || ws.readyState !== WebSocket.OPEN) return false;
    setNotice(null);
    ws.send(JSON.stringify({ type: "approval_request", request: req }));
    return true;
  }, []);

  return { status, peers, notice, request };
}

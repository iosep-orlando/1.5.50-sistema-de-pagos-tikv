"use client";
import { useEffect, useState } from "react";
import QRCode from "qrcode";

import type { Peers } from "@/lib/useComm";

export function PairingCard({ room, mobileUrl, peers, status, onNewRoom }: {
  room: string;
  mobileUrl: string;
  peers: Peers;
  status: "connecting" | "open" | "closed";
  onNewRoom: () => void;
}) {
  const link = `${mobileUrl}?room=${room}`;
  const [qr, setQr] = useState<string>("");
  useEffect(() => {
    QRCode.toString(link, { type: "svg", margin: 0, color: { dark: "#17202b", light: "#ffffff00" } }).then(setQr).catch(() => setQr(""));
  }, [link]);

  const connected = peers.mobile > 0;
  return (
    <section className="panel emparejar" aria-labelledby="t-emparejar">
      <h2 id="t-emparejar">Tu celular aprueba</h2>
      <div className="qr" aria-label={`Código QR que abre ${link}`} dangerouslySetInnerHTML={{ __html: qr }} />
      <p className="codigo mono" aria-label="Código de sala">{room}</p>
      <p className={connected ? "estado ok" : "estado"} role="status">
        <span className="punto" aria-hidden="true" />
        {status !== "open" ? "Conectando con el servidor de mensajes…" : connected ? `Celular conectado${peers.mobile > 1 ? ` (${peers.mobile})` : ""}` : "Esperando al celular"}
      </p>
      <p className="nota">Escaneá el código con la cámara o abrí <a href={link} target="_blank" rel="noreferrer">la app móvil</a> en otra pestaña.</p>
      <button type="button" className="enlace" onClick={onNewRoom}>Usar otro código</button>
    </section>
  );
}

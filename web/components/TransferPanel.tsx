"use client";
import { useState } from "react";

import { type FlowState, isFinal, steps } from "@/lib/flow";
import { amount, parseAmount, shortHash } from "@/lib/format";

export function TransferPanel({ from, others, balance, hasPending, flow, mobileReady, notice, onSend, onCancel, onReset, onResume }: {
  from: `0x${string}`;
  others: { index: number; address: `0x${string}` }[];
  balance: string | null;
  hasPending: boolean;
  flow: FlowState;
  mobileReady: boolean;
  notice: string | null;
  onSend: (to: `0x${string}`, value: bigint) => void;
  onCancel: () => void;
  onReset: () => void;
  onResume: () => void;
}) {
  const [to, setTo] = useState<string>("");
  const [value, setValue] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  const busy = flow.phase !== "idle" && !isFinal(flow.phase);
  const target = (to || others[0]?.address) as `0x${string}`;

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const v = parseAmount(value);
    if (v === null) return setFormError("Escribí un monto entero mayor que 0, por ejemplo 150.");
    if (balance !== null && v > BigInt(balance)) return setFormError(`El saldo alcanza hasta ${amount(balance)}.`);
    setFormError(null);
    onSend(target, v);
  };

  return (
    <section className="panel transferir" aria-labelledby="t-transferir">
      <h2 id="t-transferir">Transferir</h2>
      {flow.phase === "idle" || isFinal(flow.phase) ? (
        <form onSubmit={submit} noValidate>
          {isFinal(flow.phase) && <Resultado flow={flow} onReset={onReset} />}
          <label htmlFor="desde">Desde</label>
          <p id="desde" className="mono fijo">{from} · saldo {balance === null ? "…" : amount(balance)}</p>
          <label htmlFor="para">Para</label>
          <select id="para" value={target} onChange={(e) => setTo(e.target.value)}>
            {others.map((o) => (
              <option key={o.address} value={o.address}>Cuenta {o.index} · {shortHash(o.address)}</option>
            ))}
          </select>
          <label htmlFor="monto">Monto</label>
          <input id="monto" inputMode="numeric" autoComplete="off" placeholder="150" value={value} onChange={(e) => setValue(e.target.value)} aria-describedby="error-monto" />
          <p id="error-monto" className="error-form" role="alert">{formError}</p>
          {hasPending && (
            <div className="aviso">
              <p>Esta cuenta ya tiene una transferencia esperando aprobación: hasta que se apruebe o se rechace no puede enviar otra.</p>
              <button type="button" className="secundario" onClick={onResume}>Retomar esa transferencia</button>
            </div>
          )}
          {!mobileReady && <p className="aviso">Todavía no hay un celular conectado: podés enviar igual y abrir la app móvil después.</p>}
          <button type="submit" disabled={hasPending}>Firmar y pedir aprobación</button>
        </form>
      ) : (
        <div className="en-curso">
          <p className="resumen">
            <strong>{amount(flow.value ?? "0")}</strong> a <span className="mono">{shortHash(flow.to ?? "")}</span>
            {flow.hash && <> · <span className="mono">{shortHash(flow.hash)}</span></>}
          </p>
          <Pasos flow={flow} />
          {flow.phase === "waiting" && (
            <>
              <p className="nota">{notice ?? (mobileReady ? "Revisá el celular: ahí aparece el pedido con Aprobar y Rechazar." : "Abrí la app móvil con el código de la izquierda: el pedido le llega apenas se conecte.")}</p>
              <button type="button" className="secundario" onClick={onCancel}>Cancelar desde la web</button>
            </>
          )}
          {busy && flow.phase !== "waiting" && <p className="nota">Firmando el permiso y avisando a la API…</p>}
        </div>
      )}
    </section>
  );
}

function Pasos({ flow }: { flow: FlowState }) {
  return (
    <ol className="pasos">
      {steps(flow).map((s) => (
        <li key={s.label} className={s.state}>{s.label}</li>
      ))}
    </ol>
  );
}

function Resultado({ flow, onReset }: { flow: FlowState; onReset: () => void }) {
  return (
    <div className={`resultado ${flow.phase}`} role="status">
      <Pasos flow={flow} />
      {flow.phase === "failed" && <p className="error-form">{flow.error}</p>}
      <button type="button" className="enlace" onClick={onReset}>Limpiar</button>
    </div>
  );
}

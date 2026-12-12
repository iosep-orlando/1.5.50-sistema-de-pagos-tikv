import type { Transaction } from "@/lib/sdk";
import { amount, shortHash, timeAgo } from "@/lib/format";

const LABEL = { pending: "pendiente", confirmed: "confirmada", cancelled: "cancelada" } as const;

export function History({ address, txs, now }: { address: string; txs: Transaction[]; now: number }) {
  const me = address.toLowerCase();
  return (
    <section className="panel historial" aria-labelledby="t-historial">
      <h2 id="t-historial">Movimientos de la cuenta</h2>
      {txs.length === 0 ? (
        <p className="vacio">Esta cuenta todavía no envió ni recibió nada.</p>
      ) : (
        <div className="tabla">
        <table>
          <thead>
            <tr><th scope="col">Cuándo</th><th scope="col">Con</th><th scope="col" className="num">Monto</th><th scope="col">Estado</th><th scope="col">Hash</th></tr>
          </thead>
          <tbody>
            {txs.map((t) => {
              const out = t.from.toLowerCase() === me;
              return (
                <tr key={t.hash} className={t.status}>
                  <td>{timeAgo(t.receivedAt, now)}</td>
                  <td className="mono">{out ? "→ " : "← "}{shortHash(out ? t.to : t.from)}</td>
                  <td className={`num ${out ? "sale" : "entra"}`}>{out ? "−" : "+"}{amount(t.value)}</td>
                  <td><span className={`etiqueta ${t.status}`}>{LABEL[t.status]}</span></td>
                  <td className="mono">{shortHash(t.hash)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        </div>
      )}
    </section>
  );
}

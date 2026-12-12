"use client";
import { useEffect, useRef } from "react";

import type { TangleStats, Transaction } from "@/lib/sdk";
import { amount, shortHash } from "@/lib/format";
import { layoutTangle } from "@/lib/tangleLayout";

export function TangleView({ txs, stats, highlight }: { txs: Transaction[]; stats: TangleStats | null; highlight?: string }) {
  const l = layoutTangle(txs);
  // Lo nuevo entra por la derecha: el lienzo arranca (y se queda) mostrando ese borde.
  const lienzo = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = lienzo.current;
    if (el) el.scrollLeft = el.scrollWidth;
  }, [l.width]);
  return (
    <section className="panel tangle" aria-labelledby="t-tangle">
      <div className="cabecera">
        <h2 id="t-tangle">El TANGLE</h2>
        {stats && (
          <dl className="cifras">
            <div><dt>confirmadas</dt><dd>{amount(stats.confirmed)}</dd></div>
            <div><dt>pendientes</dt><dd>{stats.pending}</dd></div>
            <div><dt>tips</dt><dd>{stats.tips}</dd></div>
            <div><dt>volumen</dt><dd>{amount(stats.volume)}</dd></div>
          </dl>
        )}
      </div>
      <p className="nota">Cada transacción aprueba a dos anteriores: los hilos van hacia las que aprueba. Las más nuevas, a la derecha.</p>
      {l.nodes.length === 0 ? (
        <p className="vacio">Todavía no hay transacciones. Corré el seed o hacé la primera transferencia.</p>
      ) : (
        <div className="lienzo" ref={lienzo} tabIndex={0} aria-label="Grafo del TANGLE, desplazable">
          <svg viewBox={`0 0 ${Math.max(l.width, 300)} ${l.height}`} width={Math.max(l.width, 300)} height={l.height} role="img" aria-label={`Grafo con las ${l.nodes.length} transacciones más recientes`}>
            {l.edges.map((e) => (
              <path key={`${e.from}-${e.to}`} className={e.offscreen ? "hilo fuera" : "hilo"} d={`M${e.x1},${e.y1} C${(e.x1 + e.x2) / 2},${e.y1} ${(e.x1 + e.x2) / 2},${e.y2} ${e.x2},${e.y2}`} />
            ))}
            {l.nodes.map((n) => (
              <g key={n.hash} className={`nudo ${n.status}${n.tip ? " tip" : ""}${n.genesis ? " genesis" : ""}${n.hash === highlight ? " nuevo" : ""}`} transform={`translate(${n.x},${n.y})`}>
                <title>{`${shortHash(n.hash, 10, 6)} · ${n.genesis ? "génesis" : n.status}${n.tip ? " · tip" : ""} · ${n.approvals} aprobaciones`}</title>
                <circle r={n.tip ? 8 : 6} />
              </g>
            ))}
          </svg>
        </div>
      )}
      <ul className="leyenda" aria-label="Referencias">
        <li><span className="muestra confirmed" />confirmada</li>
        <li><span className="muestra tip" />tip (todavía nadie la aprobó)</li>
        <li><span className="muestra pending" />pendiente de aprobación</li>
        <li><span className="muestra cancelled" />cancelada</li>
      </ul>
    </section>
  );
}

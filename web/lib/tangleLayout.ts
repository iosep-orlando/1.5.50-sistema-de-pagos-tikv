// Dónde dibujar cada transacción del TANGLE. Sin React: entra una lista, sale geometría.
//
// - x: orden de llegada (de izquierda a derecha, la más nueva a la derecha).
// - y: un carril fijo por hash, así un nodo no salta de lugar cuando llegan otros.
// - aristas: de cada transacción a sus dos padres (las que aprueba).

import type { Transaction } from "./sdk";

export interface NodeBox {
  hash: string;
  x: number;
  y: number;
  status: Transaction["status"];
  tip: boolean;
  genesis: boolean;
  approvals: number;
}

export interface Edge {
  from: string;
  to: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  /** El padre quedó fuera de la ventana visible: se dibuja un hilo que sale por la izquierda. */
  offscreen: boolean;
}

export interface Layout {
  nodes: NodeBox[];
  edges: Edge[];
  width: number;
  height: number;
}

export function laneOf(hash: string, lanes: number): number {
  return parseInt(hash.slice(2, 6), 16) % lanes;
}

export function layoutTangle(txs: Transaction[], opts: { lanes?: number; dx?: number; dy?: number; pad?: number; max?: number } = {}): Layout {
  const { lanes = 5, dx = 46, dy = 34, pad = 24, max = 36 } = opts;
  const shown = [...txs].sort((a, b) => a.receivedAt - b.receivedAt || a.hash.localeCompare(b.hash)).slice(-max);
  const pos = new Map<string, { x: number; y: number }>();
  const nodes: NodeBox[] = shown.map((t, i) => {
    const p = { x: pad + i * dx, y: pad + laneOf(t.hash, lanes) * dy };
    pos.set(t.hash, p);
    return {
      hash: t.hash,
      ...p,
      status: t.status,
      tip: t.status === "confirmed" && t.approvals === 0,
      genesis: t.genesis,
      approvals: t.approvals,
    };
  });
  const edges: Edge[] = [];
  for (const t of shown) {
    if (t.genesis) continue;
    const a = pos.get(t.hash)!;
    for (const parent of t.parents) {
      const b = pos.get(parent);
      edges.push(
        b
          ? { from: t.hash, to: parent, x1: a.x, y1: a.y, x2: b.x, y2: b.y, offscreen: false }
          : { from: t.hash, to: parent, x1: a.x, y1: a.y, x2: 0, y2: pad + laneOf(parent, lanes) * dy, offscreen: true },
      );
    }
  }
  return { nodes, edges, width: pad * 2 + Math.max(0, shown.length - 1) * dx, height: pad * 2 + (lanes - 1) * dy };
}

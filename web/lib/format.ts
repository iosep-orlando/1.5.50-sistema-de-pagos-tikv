// Formatos para mostrar: montos, hashes y tiempos.

export function shortHash(h: string, head = 6, tail = 4): string {
  return h.length <= head + tail + 3 ? h : `${h.slice(0, head)}…${h.slice(-tail)}`;
}

/** Montos enteros con separador de miles (es-AR): 12.345 */
export function amount(v: string | bigint | number): string {
  const s = BigInt(v).toString();
  return s.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

export function timeAgo(ms: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 5) return "recién";
  if (s < 60) return `hace ${s} s`;
  const m = Math.round(s / 60);
  if (m < 60) return `hace ${m} min`;
  const h = Math.round(m / 60);
  return h < 24 ? `hace ${h} h` : `hace ${Math.round(h / 24)} d`;
}

/** Entero positivo escrito por la persona ("1.500" o "1500"). null si no es válido. */
export function parseAmount(input: string): bigint | null {
  const clean = input.trim().replace(/\./g, "");
  if (!/^[0-9]{1,30}$/.test(clean)) return null;
  const v = BigInt(clean);
  return v > 0n ? v : null;
}

import type { Account } from "@/lib/sdk";
import { amount, shortHash } from "@/lib/format";

export function AccountPanel({ addresses, accounts, active, onSelect }: {
  addresses: `0x${string}`[];
  accounts: Map<string, Account>;
  active: number;
  onSelect: (i: number) => void;
}) {
  return (
    <section className="panel cuentas" aria-labelledby="t-cuentas">
      <h2 id="t-cuentas">Cuenta activa</h2>
      <p className="nota">Las 10 cuentas de la mnemonic de pruebas (m/44&apos;/60&apos;/0&apos;/0/i). Las claves se derivan en este navegador.</p>
      <ul>
        {addresses.map((a, i) => {
          const acct = accounts.get(a.toLowerCase());
          return (
            <li key={a}>
              <button type="button" className={i === active ? "cuenta activa" : "cuenta"} aria-pressed={i === active} onClick={() => onSelect(i)}>
                <span className="idx">{i}</span>
                <span className="mono">{shortHash(a)}</span>
                <span className="saldo">{acct ? amount(acct.balance) : "…"}</span>
                {acct?.pending && <span className="marca-pend" title="Tiene una transferencia esperando aprobación">pendiente</span>}
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

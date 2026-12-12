// Seed: 10 cuentas de la mnemonic de pruebas y ~100 movimientos firmados y confirmados.
//
//   RPC_URL=http://localhost:8545  MOVES=100  SEED=42  npm start
//
// Cada movimiento recorre el flujo real (enviar → queda pendiente → confirmar firmando),
// solo que confirma directo, sin pasar por el móvil.

import { pathToFileURL } from "node:url";

import type { Hex } from "viem";

import { PaymentClient, RpcError, deriveAccount, signApproval } from "./sdk.js";

const RPC_URL = process.env.RPC_URL ?? "http://localhost:8545";
const MOVES = Number(process.env.MOVES ?? 100);
const ACCOUNTS = 10;

/** PRNG determinista (mulberry32): con la misma SEED salen los mismos movimientos. */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

async function waitForApi(api: PaymentClient) {
  for (let i = 0; i < 30; i++) {
    try {
      return await api.getStats();
    } catch {
      await new Promise((r) => setTimeout(r, 1000));
    }
  }
  throw new Error(`la API no responde en ${RPC_URL}: ¿está corriendo \`cd api && cargo run\`?`);
}

async function main() {
  const api = new PaymentClient(RPC_URL);
  const before = await waitForApi(api);
  const accounts = Array.from({ length: ACCOUNTS }, (_, i) => deriveAccount(i));
  console.log(`Cuentas (m/44'/60'/0'/0/0..${ACCOUNTS - 1}):`);
  for (const [i, a] of accounts.entries()) {
    const acct = await api.getAccount(a.address);
    console.log(`  ${i}  ${a.address}  saldo ${acct.balance}`);
  }

  // Los movimientos van en rondas de 1 a 4 cuentas distintas que envían a la vez, como
  // varios usuarios simultáneos: piden tips sobre el mismo estado del TANGLE y por eso
  // el grafo se abre en ramas. Uno detrás de otro quedaría una sola fila con 1 tip.
  const random = rng(Number(process.env.SEED ?? 42));
  let ok = 0;
  let attempts = 0;
  const failures: string[] = [];
  while (ok < MOVES && attempts < MOVES * 3) {
    const size = Math.min(1 + Math.floor(random() * 4), MOVES - ok);
    const senders = new Set<number>();
    while (senders.size < size) senders.add(Math.floor(random() * ACCOUNTS));
    const round = [...senders].map((i) => {
      let j = Math.floor(random() * (ACCOUNTS - 1));
      if (j >= i) j++;
      return { from: accounts[i], to: accounts[j].address as Hex, pick: random() };
    });
    attempts += round.length;
    const sent = await Promise.all(
      round.map(async ({ from, to, pick }) => {
        try {
          const acct = await api.getAccount(from.address);
          const balance = BigInt(acct.balance);
          if (balance < 2n || acct.pending) return null;
          const cap = balance / 4n < 500n ? balance / 4n : 500n;
          const value = 1n + BigInt(Math.floor(pick * Number(cap)));
          return { from, to, hash: await api.send(from, to, value) };
        } catch (e) {
          failures.push(`${from.address} → ${to}: ${e instanceof RpcError ? `[${e.code}] ` : ""}${(e as Error).message}`);
          return null;
        }
      }),
    );
    for (const s of sent) {
      if (!s) continue;
      try {
        await api.confirm(s.hash, await signApproval(s.from, "confirm", s.hash));
        ok++;
        if (ok % 10 === 0) process.stdout.write(`  ${ok} movimientos confirmados\n`);
      } catch (e) {
        failures.push(`${s.from.address} → ${s.to}: ${e instanceof RpcError ? `[${e.code}] ` : ""}${(e as Error).message}`);
      }
    }
  }

  const after = await api.getStats();
  console.log(`\nListo: ${ok} movimientos confirmados (antes había ${before.confirmed}, ahora ${after.confirmed}).`);
  console.log(`TANGLE: ${after.tips} tips, volumen total ${after.volume}.`);
  if (failures.length) {
    console.log(`${failures.length} fallaron:`);
    for (const f of failures.slice(0, 10)) console.log(`  ${f}`);
    process.exitCode = 1;
  }
}

// Solo corre si se ejecuta este archivo (los tests lo importan para usar rng).
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`error: ${e.message}`);
    process.exit(1);
  });
}

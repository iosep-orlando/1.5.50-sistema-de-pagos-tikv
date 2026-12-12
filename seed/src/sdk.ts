// Cliente de la API de pagos: arma y firma transacciones igual que el servidor Rust las verifica.
//
// Este archivo está copiado tal cual en web/lib/sdk.ts; el CI verifica que sean idénticos.
//
//   datos firmados = RLP([chainId, from, to, value, nonce, [padre1, padre2], timestamp])
//   firma          = secp256k1 sobre keccak256(datos firmados), v = 27/28
//   raw            = RLP([...datos, v, r, s])

import { type Hex, type LocalAccount, keccak256, toRlp } from "viem";
import { mnemonicToAccount } from "viem/accounts";

/** La mnemonic de pruebas estándar (Hardhat/Foundry). Pública: nunca usarla con dinero real. */
export const TEST_MNEMONIC = "test test test test test test test test test test test junk";
export const CHAIN_ID = 1337n;
export const ZERO_HASH: Hex = `0x${"00".repeat(32)}`;

/** Cuenta i de la mnemonic, derivación m/44'/60'/0'/0/i. */
export function deriveAccount(index: number, mnemonic = TEST_MNEMONIC): LocalAccount {
  return mnemonicToAccount(mnemonic, { addressIndex: index });
}

export interface UnsignedTx {
  chainId: bigint;
  from: Hex;
  to: Hex;
  value: bigint;
  nonce: Hex;
  parents: [Hex, Hex];
  timestamp: bigint;
}

/** Entero para RLP: big-endian sin ceros a la izquierda; el 0 es la cadena vacía. */
export function rlpInt(n: bigint): Hex {
  if (n < 0n) throw new Error("RLP: entero negativo");
  if (n === 0n) return "0x";
  const hex = n.toString(16);
  return `0x${hex.length % 2 ? "0" : ""}${hex}`;
}

/** Quita ceros a la izquierda de r o s (van en RLP como enteros). */
function trimBytes(h: Hex): Hex {
  return rlpInt(BigInt(h));
}

function fields(tx: UnsignedTx): (Hex | Hex[])[] {
  return [
    rlpInt(tx.chainId),
    tx.from.toLowerCase() as Hex,
    tx.to.toLowerCase() as Hex,
    rlpInt(tx.value),
    tx.nonce,
    [tx.parents[0], tx.parents[1]],
    rlpInt(tx.timestamp),
  ];
}

export function signingHash(tx: UnsignedTx): Hex {
  return keccak256(toRlp(fields(tx)));
}

/** Firma y codifica. Devuelve el raw para eth_sendRawTransaction y su hash. */
export async function signTransaction(account: LocalAccount, tx: UnsignedTx): Promise<{ raw: Hex; hash: Hex }> {
  if (!account.sign) throw new Error("la cuenta no puede firmar hashes");
  if (account.address.toLowerCase() !== tx.from.toLowerCase()) throw new Error("from no coincide con la cuenta que firma");
  const sig = await account.sign({ hash: signingHash(tx) });
  const r = `0x${sig.slice(2, 66)}` as Hex;
  const s = `0x${sig.slice(66, 130)}` as Hex;
  const v = BigInt(`0x${sig.slice(130, 132)}`);
  const raw = toRlp([...fields(tx), rlpInt(v), trimBytes(r), trimBytes(s)]);
  return { raw, hash: keccak256(raw) };
}

/** Firma del permiso para confirmar o cancelar (EIP-191, el "firmar mensaje" de las billeteras). */
export function signApproval(account: LocalAccount, action: "confirm" | "cancel", hash: Hex): Promise<Hex> {
  return account.signMessage({ message: `${action} ${hash.toLowerCase()}` });
}

export class RpcError extends Error {
  constructor(
    public code: number,
    message: string,
  ) {
    super(message);
  }
}

export interface Account {
  address: Hex;
  balance: string;
  nonce: Hex;
  pending: Hex | null;
  sent: number;
  received: number;
}

export interface Transaction {
  hash: Hex;
  from: Hex;
  to: Hex;
  value: string;
  nonce: Hex;
  parents: [Hex, Hex];
  timestamp: number;
  status: "pending" | "confirmed" | "cancelled";
  receivedAt: number;
  settledAt: number | null;
  approvals: number;
  genesis: boolean;
}

export interface TangleStats {
  confirmed: number;
  pending: number;
  cancelled: number;
  accounts: number;
  volume: string;
  tips: number;
  genesis: number;
}

export class PaymentClient {
  private id = 0;
  constructor(private url: string) {}

  async call<T>(method: string, params: unknown[] = []): Promise<T> {
    const res = await fetch(this.url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: ++this.id, method, params }),
    });
    if (!res.ok) throw new RpcError(-32603, `HTTP ${res.status} desde ${this.url}`);
    const body = await res.json();
    if (body.error) throw new RpcError(body.error.code, body.error.message);
    return body.result as T;
  }

  getAccount(address: Hex) {
    return this.call<Account>("payment_getAccount", [address]);
  }
  getTransaction(hash: Hex) {
    return this.call<Transaction | null>("eth_getTransactionByHash", [hash]);
  }
  getTransactions(opts: { address?: Hex; limit?: number } = {}) {
    return this.call<Transaction[]>("payment_getTransactions", [opts]);
  }
  getStats() {
    return this.call<TangleStats>("payment_getTangleStats");
  }
  getTips() {
    return this.call<{ tips: Hex[]; suggested: Hex[] }>("payment_getTips");
  }
  sendRaw(raw: Hex) {
    return this.call<Hex>("eth_sendRawTransaction", [raw]);
  }
  confirm(hash: Hex, signature: Hex) {
    return this.call<Transaction>("payment_confirmTransaction", [{ hash, signature }]);
  }
  cancel(hash: Hex, signature: Hex) {
    return this.call<Transaction>("payment_cancelTransaction", [{ hash, signature }]);
  }

  /** Arma (nonce y padres sacados de la API), firma y envía. Queda pendiente de aprobación. */
  async send(account: LocalAccount, to: Hex, value: bigint): Promise<Hex> {
    const [acct, tips] = await Promise.all([this.getAccount(account.address), this.getTips()]);
    if (tips.suggested.length < 2) throw new Error("el TANGLE no tiene dos transacciones para aprobar");
    const { raw } = await signTransaction(account, {
      chainId: CHAIN_ID,
      from: account.address,
      to,
      value,
      nonce: acct.nonce,
      parents: [tips.suggested[0], tips.suggested[1]],
      timestamp: BigInt(Date.now()),
    });
    return this.sendRaw(raw);
  }
}

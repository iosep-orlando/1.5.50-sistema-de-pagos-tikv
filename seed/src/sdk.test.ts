import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { hashMessage, recoverAddress, recoverMessageAddress } from "viem";
import { privateKeyToAccount } from "viem/accounts";

import { CHAIN_ID, ZERO_HASH, deriveAccount, rlpInt, signApproval, signTransaction, signingHash } from "./sdk.js";
import { rng } from "./index.js";

// El mismo vector está en api/src/model/transaction.rs: si alguno cambia el formato, fallan los dos.
const VIEM_RAW =
  "0xf8de820539941a642f0e3c3af545e7acbd38b07251b3990914f194090909090909090909090909090909090909090981faa00000000000000000000000000000000000000000000000000000000000000000f842a00101010101010101010101010101010101010101010101010101010101010101a0020202020202020202020202020202020202020202020202020202020202020286018bcfe568001ca0fcaea36e014e497b7a6ac7971474b1bb064ecf20b87b5a5218f6faff2c11ee0aa0738efc7c484ca6de5f250e62c285f7dbdb68a7679043233f103ae59a69b256d7";

const fixedTx = (from: `0x${string}`) => ({
  chainId: CHAIN_ID,
  from,
  to: `0x${"09".repeat(20)}` as const,
  value: 250n,
  nonce: ZERO_HASH,
  parents: [`0x${"01".repeat(32)}`, `0x${"02".repeat(32)}`] as [`0x${string}`, `0x${string}`],
  timestamp: 1_700_000_000_000n,
});

test("vector cruzado: TypeScript firma exactamente los mismos bytes que Rust", async () => {
  const acct = privateKeyToAccount(`0x${"01".repeat(32)}`);
  const { raw, hash } = await signTransaction(acct, fixedTx(acct.address));
  assert.equal(raw, VIEM_RAW);
  assert.equal(hash, "0xf8390511ca7c9af6642b0c532f94360c2eeac4a09643a056d8cb0f82eaf3ffb2");
});

test("la firma recupera a quien firmó", async () => {
  const acct = deriveAccount(3);
  const tx = fixedTx(acct.address);
  const signature = await acct.sign!({ hash: signingHash(tx) });
  assert.equal(await recoverAddress({ hash: signingHash(tx), signature }), acct.address);
  await assert.rejects(signTransaction(acct, { ...tx, from: deriveAccount(4).address }), /from no coincide/);
});

test("BIP39: las 10 cuentas derivadas son las de genesis.json", () => {
  const genesis = JSON.parse(readFileSync(new URL("../../api/genesis.json", import.meta.url), "utf8"));
  const derived = Array.from({ length: 10 }, (_, i) => deriveAccount(i).address.toLowerCase());
  assert.deepEqual(derived, genesis.accounts.map((a: { address: string }) => a.address.toLowerCase()));
  assert.equal(deriveAccount(0).address, "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266");
});

test("aprobación EIP-191: confirm y cancel firman mensajes distintos", async () => {
  const acct = deriveAccount(0);
  const hash = `0x${"ab".repeat(32)}` as const;
  const sig = await signApproval(acct, "confirm", hash);
  assert.equal(await recoverMessageAddress({ message: `confirm ${hash}`, signature: sig }), acct.address);
  assert.notEqual(await recoverMessageAddress({ message: `cancel ${hash}`, signature: sig }), acct.address);
  assert.equal(hashMessage("hello"), "0x50b2c43fd39106bafbba0da34fc430e1f91e3c96ea2acee2bc34119f92b37750");
});

test("enteros RLP sin ceros a la izquierda", () => {
  assert.equal(rlpInt(0n), "0x");
  assert.equal(rlpInt(1n), "0x01");
  assert.equal(rlpInt(256n), "0x0100");
  assert.throws(() => rlpInt(-1n));
});

test("PRNG determinista", () => {
  const a = rng(7), b = rng(7);
  const xs = [a(), a(), a()];
  assert.deepEqual(xs, [b(), b(), b()]);
  assert.ok(xs.every((x) => x >= 0 && x < 1));
});

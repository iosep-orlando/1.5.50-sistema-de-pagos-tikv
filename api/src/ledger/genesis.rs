//! Arranque del sistema: saldos iniciales y los dos primeros nodos del TANGLE.
//!
//! Las cuentas iniciales salen de `genesis.json`: las 10 direcciones de la mnemonic
//! de pruebas estándar (`test test … junk`, derivación m/44'/60'/0'/0/i).

use serde::Deserialize;

use crate::crypto::{Address, Hash, keccak256, parse_fixed};
use crate::error::{Result, RpcError};
use crate::ledger::Stats;
use crate::model::{Account, Status, Transaction, ZERO_HASH};
use crate::storage::{StoreTxn, get_json, keys, put_json};

/// Dos génesis: toda transacción necesita dos padres distintos desde la primera.
pub const GENESIS_TXS: u32 = 2;

pub fn genesis_hash(i: u32) -> Hash {
    keccak256(format!("payment-tangle/genesis/{i}").as_bytes())
}

#[derive(Deserialize)]
struct File {
    accounts: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    address: String,
    balance: String,
}

/// Lee `genesis.json` (dirección + saldo inicial en unidades enteras).
pub fn parse(json: &str) -> Result<Vec<(Address, u128)>> {
    let f: File = serde_json::from_str(json)
        .map_err(|e| RpcError::InvalidParams(format!("genesis.json: {e}")))?;
    f.accounts
        .iter()
        .map(|e| {
            let a = parse_fixed::<20>(&e.address, "genesis.address")?;
            let b = e.balance.parse::<u128>().map_err(|_| {
                RpcError::InvalidParams(format!("genesis: saldo inválido {}", e.balance))
            })?;
            Ok((a, b))
        })
        .collect()
}

/// Devuelve `true` si creó el génesis, `false` si ya existía.
pub async fn apply<T: StoreTxn>(
    t: &mut T,
    allocations: &[(Address, u128)],
    chain_id: u64,
    now: u64,
) -> Result<bool> {
    if t.get(keys::GENESIS).await?.is_some() {
        return Ok(false);
    }
    for i in 0..GENESIS_TXS {
        let h = genesis_hash(i);
        let tx = Transaction {
            hash: h,
            chain_id,
            from: [0; 20],
            to: [0; 20],
            value: 0,
            nonce: ZERO_HASH,
            parents: [ZERO_HASH; 2],
            timestamp: now,
            signature: [0; 65],
            status: Status::Confirmed,
            received_at: now,
            settled_at: Some(now),
            approvals: 0,
            genesis: true,
        };
        put_json(t, keys::tx(&h), &tx).await?;
        t.put(keys::tip(&h), Vec::new()).await?;
        t.put(keys::feed(now.saturating_sub(i as u64 + 1), &h), h.to_vec())
            .await?;
    }
    for (addr, balance) in allocations {
        let mut acct: Account = get_json(t, &keys::account(addr))
            .await?
            .unwrap_or_else(|| Account::new(*addr));
        acct.balance = *balance;
        put_json(t, keys::account(addr), &acct).await?;
    }
    let stats = Stats {
        accounts: allocations.len() as u64,
        ..Default::default()
    };
    put_json(t, keys::STATS.to_vec(), &stats).await?;
    t.put(keys::GENESIS.to_vec(), b"1".to_vec()).await?;
    Ok(true)
}

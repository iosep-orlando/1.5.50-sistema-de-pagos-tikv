//! Reglas del sistema de pagos. Cada operación es UNA transacción de TiKV:
//! o se aplica entera (saldos, nonce, TANGLE, contadores) o no se aplica nada.
//!
//! Ciclo de vida de un pago:
//! ```text
//! eth_sendRawTransaction ──► pending ──► payment_confirmTransaction ──► confirmed (entra al TANGLE)
//!                                  └──► payment_cancelTransaction  ──► cancelled
//! ```
//! El dinero se mueve recién al confirmar; mientras tanto el emisor no puede enviar otra.

pub mod genesis;
pub mod tangle;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::crypto::{Address, Hash, eip191_hash, hex0x, recover_signer};
use crate::error::{Result, RpcError};
use crate::model::{Account, Status, Transaction};
use crate::storage::{Store, StoreTxn, get_json, keys, put_json};

/// Reintenta una operación si TiKV detecta un conflicto de escritura al confirmar.
/// `$body` usa `$t` (la transacción) y devuelve un futuro con el resultado.
macro_rules! retry {
    ($store:expr, |$t:ident| $body:expr) => {{
        let mut attempt = 0u32;
        loop {
            let mut $t = $store.begin().await?;
            match $body.await {
                Ok(value) => match $t.commit().await {
                    Ok(()) => break Ok(value),
                    Err(RpcError::Conflict) if attempt < MAX_RETRIES => {
                        attempt += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(5 << attempt)).await;
                    }
                    Err(e) => break Err(e),
                },
                Err(e) => {
                    let _ = $t.rollback().await;
                    if matches!(e, RpcError::Conflict) && attempt < MAX_RETRIES {
                        attempt += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(5 << attempt)).await;
                        continue;
                    }
                    break Err(e);
                }
            }
        }
    }};
}

/// Como `retry!` pero de solo lectura: deshace al final y reintenta si una lectura tropezó
/// con el lock de otra transacción en vuelo.
macro_rules! read {
    ($store:expr, |$t:ident| $body:expr) => {{
        let mut attempt = 0u32;
        loop {
            let mut $t = $store.begin().await?;
            let result = $body.await;
            let _ = $t.rollback().await;
            match result {
                Err(RpcError::Conflict) if attempt < MAX_RETRIES => {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(5 << attempt)).await;
                }
                other => break other,
            }
        }
    }};
}

const MAX_RETRIES: u32 = 6;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub confirmed: u64,
    pub pending: u64,
    pub cancelled: u64,
    pub accounts: u64,
    pub volume: u128,
}

pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    })
}

#[derive(Clone)]
pub struct Config {
    pub chain_id: u64,
    /// Una transacción pendiente más vieja que esto se cancela sola si el emisor envía otra.
    pub pending_ttl_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            chain_id: 1337,
            pending_ttl_ms: 10 * 60 * 1000,
        }
    }
}

pub struct Ledger<S: Store> {
    store: S,
    cfg: Config,
    clock: Clock,
}

async fn load_account<T: StoreTxn>(t: &mut T, a: &Address) -> Result<Option<Account>> {
    get_json(t, &keys::account(a)).await
}

async fn load_tx<T: StoreTxn>(t: &mut T, h: &Hash) -> Result<Option<Transaction>> {
    get_json(t, &keys::tx(h)).await
}

async fn load_stats<T: StoreTxn>(t: &mut T) -> Result<Stats> {
    Ok(get_json(t, keys::STATS).await?.unwrap_or_default())
}

/// Quién está autorizado a confirmar o cancelar: el mismo que firmó la transacción,
/// firmando además el mensaje `confirm <hash>` / `cancel <hash>` (EIP-191).
fn authorize(action: &str, tx: &Transaction, signature: &[u8]) -> Result<()> {
    let message = format!("{action} {}", hex0x(&tx.hash));
    let signer = recover_signer(&eip191_hash(&message), signature)?;
    if signer != tx.from {
        return Err(RpcError::Unauthorized(format!(
            "solo {} puede {action} esta transacción",
            hex0x(&tx.from)
        )));
    }
    Ok(())
}

impl<S: Store> Ledger<S> {
    pub fn new(store: S, cfg: Config, clock: Clock) -> Self {
        Ledger { store, cfg, clock }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    /// Recibe una transacción firmada y la deja pendiente de aprobación.
    pub async fn send_raw(&self, raw: &[u8]) -> Result<Hash> {
        let now = self.now();
        let tx = Transaction::decode_and_verify(raw, now)?;
        if tx.chain_id != self.cfg.chain_id {
            return Err(RpcError::Rejected(format!(
                "chainId {} (esta red es {})",
                tx.chain_id, self.cfg.chain_id
            )));
        }
        if tx.value == 0 {
            return Err(RpcError::Rejected(
                "el monto tiene que ser mayor que 0".into(),
            ));
        }
        if tx.to == tx.from {
            return Err(RpcError::Rejected(
                "no se puede pagar a la misma cuenta".into(),
            ));
        }
        retry!(self.store, |t| self.send_in(&mut t, tx.clone(), now))
    }

    async fn send_in(&self, t: &mut S::Txn, tx: Transaction, now: u64) -> Result<Hash> {
        if load_tx(t, &tx.hash).await?.is_some() {
            return Err(RpcError::Rejected("esa transacción ya fue enviada".into()));
        }
        let mut sender = load_account(t, &tx.from)
            .await?
            .ok_or(RpcError::InsufficientFunds {
                balance: 0,
                value: tx.value,
            })?;
        let mut stats = load_stats(t).await?;

        if let Some(prev) = sender.pending {
            let old = load_tx(t, &prev).await?;
            match old {
                Some(mut old) if old.received_at + self.cfg.pending_ttl_ms <= now => {
                    // Nadie la aprobó a tiempo: se cancela sola y deja pasar a la nueva.
                    old.status = Status::Cancelled;
                    old.settled_at = Some(now);
                    put_json(t, keys::tx(&old.hash), &old).await?;
                    stats.pending = stats.pending.saturating_sub(1);
                    stats.cancelled += 1;
                    sender.pending = None;
                }
                _ => return Err(RpcError::PendingExists(hex0x(&prev))),
            }
        }
        if tx.nonce != sender.nonce {
            return Err(RpcError::BadNonce {
                expected: hex0x(&sender.nonce),
                got: hex0x(&tx.nonce),
            });
        }
        if sender.balance < tx.value {
            return Err(RpcError::InsufficientFunds {
                balance: sender.balance,
                value: tx.value,
            });
        }
        tangle::check_parents(t, &tx.parents).await?;

        sender.pending = Some(tx.hash);
        put_json(t, keys::account(&tx.from), &sender).await?;
        put_json(t, keys::tx(&tx.hash), &tx).await?;
        t.put(keys::feed(now, &tx.hash), tx.hash.to_vec()).await?;
        t.put(keys::history(&tx.from, now, &tx.hash), tx.hash.to_vec())
            .await?;
        t.put(keys::history(&tx.to, now, &tx.hash), tx.hash.to_vec())
            .await?;
        stats.pending += 1;
        put_json(t, keys::STATS.to_vec(), &stats).await?;
        Ok(tx.hash)
    }

    /// El móvil aprobó: se mueve el dinero y la transacción entra al TANGLE.
    pub async fn confirm(&self, hash: &Hash, signature: &[u8]) -> Result<Value> {
        let now = self.now();
        retry!(self.store, |t| self
            .confirm_in(&mut t, hash, signature, now))
    }

    async fn confirm_in(
        &self,
        t: &mut S::Txn,
        hash: &Hash,
        signature: &[u8],
        now: u64,
    ) -> Result<Value> {
        let mut tx = load_tx(t, hash)
            .await?
            .ok_or_else(|| RpcError::NotFound(hex0x(hash)))?;
        authorize("confirm", &tx, signature)?;
        if tx.status != Status::Pending {
            return Err(RpcError::NotPending(tx.status.as_str().into()));
        }
        let mut sender = load_account(t, &tx.from)
            .await?
            .ok_or_else(|| RpcError::NotFound(hex0x(&tx.from)))?;
        if sender.balance < tx.value {
            return Err(RpcError::InsufficientFunds {
                balance: sender.balance,
                value: tx.value,
            });
        }
        let mut stats = load_stats(t).await?;
        let mut receiver = match load_account(t, &tx.to).await? {
            Some(a) => a,
            None => {
                stats.accounts += 1;
                Account::new(tx.to)
            }
        };

        sender.balance -= tx.value;
        sender.nonce = tx.hash;
        sender.pending = None;
        sender.sent += 1;
        receiver.balance += tx.value;
        receiver.received += 1;
        put_json(t, keys::account(&sender.address), &sender).await?;
        put_json(t, keys::account(&receiver.address), &receiver).await?;

        tangle::attach(t, &tx).await?;
        tx.status = Status::Confirmed;
        tx.settled_at = Some(now);
        put_json(t, keys::tx(&tx.hash), &tx).await?;

        stats.pending = stats.pending.saturating_sub(1);
        stats.confirmed += 1;
        stats.volume += tx.value;
        put_json(t, keys::STATS.to_vec(), &stats).await?;
        Ok(tx.to_json())
    }

    /// El móvil rechazó: la transacción queda cancelada y el saldo no se toca.
    pub async fn cancel(&self, hash: &Hash, signature: &[u8]) -> Result<Value> {
        let now = self.now();
        retry!(self.store, |t| self.cancel_in(&mut t, hash, signature, now))
    }

    async fn cancel_in(
        &self,
        t: &mut S::Txn,
        hash: &Hash,
        signature: &[u8],
        now: u64,
    ) -> Result<Value> {
        let mut tx = load_tx(t, hash)
            .await?
            .ok_or_else(|| RpcError::NotFound(hex0x(hash)))?;
        authorize("cancel", &tx, signature)?;
        if tx.status != Status::Pending {
            return Err(RpcError::NotPending(tx.status.as_str().into()));
        }
        let mut sender = load_account(t, &tx.from)
            .await?
            .ok_or_else(|| RpcError::NotFound(hex0x(&tx.from)))?;
        sender.pending = None;
        put_json(t, keys::account(&sender.address), &sender).await?;
        tx.status = Status::Cancelled;
        tx.settled_at = Some(now);
        put_json(t, keys::tx(&tx.hash), &tx).await?;
        let mut stats = load_stats(t).await?;
        stats.pending = stats.pending.saturating_sub(1);
        stats.cancelled += 1;
        put_json(t, keys::STATS.to_vec(), &stats).await?;
        Ok(tx.to_json())
    }

    // ---------- Consultas (transacciones de solo lectura) ----------

    pub async fn account(&self, a: &Address) -> Result<Account> {
        read!(self.store, |t| async {
            Ok(load_account(&mut t, a)
                .await?
                .unwrap_or_else(|| Account::new(*a)))
        })
    }

    pub async fn transaction(&self, h: &Hash) -> Result<Option<Transaction>> {
        read!(self.store, |t| load_tx(&mut t, h))
    }

    /// Las más nuevas primero: de una cuenta, o de todo el sistema si `address` es None.
    pub async fn transactions(
        &self,
        address: Option<&Address>,
        limit: u32,
    ) -> Result<Vec<Transaction>> {
        let prefix = match address {
            Some(a) => keys::history_prefix(a),
            None => keys::FEED_PREFIX.to_vec(),
        };
        read!(self.store, |t| async {
            let mut out = Vec::new();
            for (_, h) in t.scan_prefix(&prefix, limit.clamp(1, 500)).await? {
                let h: Hash = h
                    .try_into()
                    .map_err(|_| RpcError::Storage("índice corrupto".into()))?;
                if let Some(tx) = load_tx(&mut t, &h).await? {
                    out.push(tx);
                }
            }
            Ok(out)
        })
    }

    pub async fn stats(&self) -> Result<Value> {
        let (s, tips) = read!(self.store, |t| async {
            let s = load_stats(&mut t).await?;
            let tips = tangle::tips(&mut t, 1000).await?;
            Ok((s, tips.len()))
        })?;
        Ok(json!({
            "confirmed": s.confirmed,
            "pending": s.pending,
            "cancelled": s.cancelled,
            "accounts": s.accounts,
            "volume": s.volume.to_string(),
            "tips": tips,
            "genesis": genesis::GENESIS_TXS,
        }))
    }

    pub async fn tips(&self, limit: u32) -> Result<Value> {
        let (tips, suggested) = read!(self.store, |t| async {
            let tips = tangle::tips(&mut t, limit.clamp(2, 200)).await?;
            let seed = self.now() ^ (tips.len() as u64) << 32;
            let suggested = tangle::suggest_parents(&mut t, &tips, seed).await?;
            Ok((tips, suggested))
        })?;
        Ok(json!({
            "tips": tips.iter().map(|h| hex0x(h)).collect::<Vec<_>>(),
            "suggested": suggested.iter().map(|h| hex0x(h)).collect::<Vec<_>>(),
        }))
    }

    /// Crea las cuentas iniciales y los dos nodos génesis del TANGLE, si no existen.
    pub async fn ensure_genesis(&self, allocations: &[(Address, u128)]) -> Result<bool> {
        let now = self.now();
        retry!(self.store, |t| genesis::apply(
            &mut t,
            allocations,
            self.cfg.chain_id,
            now
        ))
    }
}

#[cfg(test)]
mod tests;

//! Los 12 métodos. Los `eth_*` siguen la forma de Ethereum (números en hex);
//! los `payment_*` son propios del TANGLE y del flujo de aprobación.

use serde_json::{Value, json};

use super::{field, param, str_param};
use crate::crypto::{hex0x, parse_fixed, parse_hex};
use crate::error::{Result, RpcError};
use crate::ledger::Ledger;
use crate::storage::Store;

pub const METHODS: [&str; 12] = [
    "eth_chainId",
    "eth_blockNumber",
    "eth_getBalance",
    "eth_getTransactionCount",
    "eth_sendRawTransaction",
    "eth_getTransactionByHash",
    "payment_getAccount",
    "payment_getTransactions",
    "payment_getTangleStats",
    "payment_getTips",
    "payment_confirmTransaction",
    "payment_cancelTransaction",
];

fn quantity(n: u128) -> Value {
    Value::String(format!("0x{n:x}"))
}

fn limit_of(params: &Value, default: u32) -> u32 {
    param(params, 0)
        .and_then(|p| p.get("limit"))
        .and_then(Value::as_u64)
        .map(|n| n as u32)
        .unwrap_or(default)
}

pub async fn call<S: Store>(ledger: &Ledger<S>, method: &str, params: &Value) -> Result<Value> {
    match method {
        "eth_chainId" => Ok(quantity(ledger.config().chain_id as u128)),
        // No hay bloques: la "altura" es la cantidad de transacciones confirmadas en el TANGLE.
        "eth_blockNumber" => {
            let s = ledger.stats().await?;
            Ok(quantity(s["confirmed"].as_u64().unwrap_or(0) as u128))
        }
        "eth_getBalance" => {
            let a = parse_fixed::<20>(str_param(params, 0, "address")?, "address")?;
            Ok(quantity(ledger.account(&a).await?.balance))
        }
        "eth_getTransactionCount" => {
            let a = parse_fixed::<20>(str_param(params, 0, "address")?, "address")?;
            Ok(quantity(ledger.account(&a).await?.sent as u128))
        }
        "eth_sendRawTransaction" => {
            let raw = parse_hex(str_param(params, 0, "transacción firmada")?, "raw")?;
            Ok(Value::String(hex0x(&ledger.send_raw(&raw).await?)))
        }
        "eth_getTransactionByHash" => {
            let h = parse_fixed::<32>(str_param(params, 0, "hash")?, "hash")?;
            Ok(ledger
                .transaction(&h)
                .await?
                .map(|t| t.to_json())
                .unwrap_or(Value::Null))
        }
        "payment_getAccount" => {
            let a = parse_fixed::<20>(str_param(params, 0, "address")?, "address")?;
            Ok(ledger.account(&a).await?.to_json())
        }
        "payment_getTransactions" => {
            let address = match param(params, 0)
                .and_then(|p| p.get("address"))
                .and_then(Value::as_str)
            {
                Some(s) => Some(parse_fixed::<20>(s, "address")?),
                None => None,
            };
            let txs = ledger
                .transactions(address.as_ref(), limit_of(params, 50))
                .await?;
            Ok(Value::Array(txs.iter().map(|t| t.to_json()).collect()))
        }
        "payment_getTangleStats" => ledger.stats().await,
        "payment_getTips" => ledger.tips(limit_of(params, 50)).await,
        "payment_confirmTransaction" | "payment_cancelTransaction" => {
            let p = param(params, 0)
                .ok_or_else(|| RpcError::InvalidParams("falta {hash, signature}".into()))?;
            let hash = parse_fixed::<32>(field(p, "hash")?, "hash")?;
            let sig = parse_hex(field(p, "signature")?, "signature")?;
            if method == "payment_confirmTransaction" {
                ledger.confirm(&hash, &sig).await
            } else {
                ledger.cancel(&hash, &sig).await
            }
        }
        other => Err(RpcError::MethodNotFound(other.to_string())),
    }
}

/// Para el log y para `GET /`: qué ofrece este servidor.
pub fn describe() -> Value {
    json!({ "jsonrpc": "2.0", "methods": METHODS })
}

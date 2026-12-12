//! Almacenamiento transaccional. TiKV en producción; memoria en los tests.
//!
//! Las dos implementaciones tienen la misma semántica optimista: se lee, se escribe
//! en un buffer y al hacer `commit` falla con `Conflict` si otro cambió lo leído.
//! El ledger reintenta en ese caso (ver `ledger::retry!`).

pub mod keys;
pub mod memory;
pub mod tikv;

use std::future::Future;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{Result, RpcError};

pub trait Store: Send + Sync + 'static {
    type Txn: StoreTxn;
    fn begin(&self) -> impl Future<Output = Result<Self::Txn>> + Send;
}

pub trait StoreTxn: Send {
    fn get(&mut self, key: &[u8]) -> impl Future<Output = Result<Option<Vec<u8>>>> + Send;
    fn put(&mut self, key: Vec<u8>, value: Vec<u8>) -> impl Future<Output = Result<()>> + Send;
    fn delete(&mut self, key: Vec<u8>) -> impl Future<Output = Result<()>> + Send;
    /// Claves que empiezan con `prefix`, en orden, como mucho `limit`.
    fn scan_prefix(
        &mut self,
        prefix: &[u8],
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(Vec<u8>, Vec<u8>)>>> + Send;
    fn commit(self) -> impl Future<Output = Result<()>> + Send;
    fn rollback(self) -> impl Future<Output = Result<()>> + Send;
}

/// Lee y deserializa JSON.
pub async fn get_json<T: DeserializeOwned, X: StoreTxn>(
    t: &mut X,
    key: &[u8],
) -> Result<Option<T>> {
    match t.get(key).await? {
        None => Ok(None),
        Some(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| {
            RpcError::Storage(format!(
                "dato corrupto en {}: {e}",
                String::from_utf8_lossy(key)
            ))
        }),
    }
}

pub async fn put_json<T: Serialize, X: StoreTxn>(t: &mut X, key: Vec<u8>, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|e| RpcError::Storage(e.to_string()))?;
    t.put(key, bytes).await
}

/// Fin exclusivo del rango de un prefijo: el prefijo con el último byte incrementado.
pub fn prefix_end(prefix: &[u8]) -> Vec<u8> {
    let mut end = prefix.to_vec();
    while let Some(last) = end.pop() {
        if last < 0xff {
            end.push(last + 1);
            return end;
        }
    }
    Vec::new() // prefijo de puros 0xff: hasta el final
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fin_de_prefijo() {
        assert_eq!(prefix_end(b"tip/"), b"tip0".to_vec());
        assert_eq!(prefix_end(&[0x61, 0xff]), vec![0x62]);
        assert_eq!(prefix_end(&[0xff]), Vec::<u8>::new());
    }
}

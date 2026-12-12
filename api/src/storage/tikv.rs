//! TiKV con el cliente transaccional oficial (`tikv-client`), en modo optimista.

use tikv_client::{Transaction, TransactionClient};

use super::{Store, StoreTxn, prefix_end};
use crate::error::{Result, RpcError};

pub struct TikvStore {
    client: TransactionClient,
    /// Prefijo de aislamiento: los tests usan uno al azar para no pisar los datos de la API.
    namespace: Vec<u8>,
}

impl TikvStore {
    /// `pd_endpoints`: direcciones de PD, por ejemplo `["127.0.0.1:2379"]`.
    pub async fn connect(pd_endpoints: Vec<String>) -> Result<Self> {
        let client = TransactionClient::new(pd_endpoints)
            .await
            .map_err(|e| RpcError::Storage(format!("no se pudo conectar a PD: {e}")))?;
        Ok(Self {
            client,
            namespace: Vec::new(),
        })
    }

    pub fn with_namespace(mut self, ns: &str) -> Self {
        self.namespace = ns.as_bytes().to_vec();
        self
    }
}

/// Errores de TiKV que se arreglan reintentando la transacción entera: otro escribió lo
/// mismo (conflicto) o una lectura tropezó con el lock de una transacción en vuelo.
fn storage(e: tikv_client::Error) -> RpcError {
    let msg = e.to_string();
    let transient = [
        "WriteConflict",
        "write conflict",
        "KeyError",
        "resolve lock",
        "KeyIsLocked",
        "TxnLockNotFound",
    ];
    if transient.iter().any(|t| msg.contains(t)) {
        RpcError::Conflict
    } else {
        RpcError::Storage(msg)
    }
}

impl Store for TikvStore {
    type Txn = TikvTxn;
    async fn begin(&self) -> Result<TikvTxn> {
        Ok(TikvTxn {
            inner: self.client.begin_optimistic().await.map_err(storage)?,
            ns: self.namespace.clone(),
        })
    }
}

pub struct TikvTxn {
    inner: Transaction,
    ns: Vec<u8>,
}

impl TikvTxn {
    fn key(&self, k: &[u8]) -> Vec<u8> {
        [self.ns.as_slice(), k].concat()
    }
}

impl StoreTxn for TikvTxn {
    async fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let k = self.key(key);
        self.inner.get(k).await.map_err(storage)
    }

    async fn put(&mut self, key: Vec<u8>, value: Vec<u8>) -> Result<()> {
        let k = self.key(&key);
        self.inner.put(k, value).await.map_err(storage)
    }

    async fn delete(&mut self, key: Vec<u8>) -> Result<()> {
        let k = self.key(&key);
        self.inner.delete(k).await.map_err(storage)
    }

    async fn scan_prefix(&mut self, prefix: &[u8], limit: u32) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let full = self.key(prefix);
        let end = prefix_end(&full);
        let ns_len = self.ns.len();
        let to_pairs =
            |it: Box<dyn Iterator<Item = tikv_client::KvPair> + Send>| -> Vec<(Vec<u8>, Vec<u8>)> {
                it.map(|kv| (Vec::<u8>::from(kv.0)[ns_len..].to_vec(), kv.1))
                    .collect()
            };
        if end.is_empty() {
            Ok(to_pairs(Box::new(
                self.inner
                    .scan(full.clone().., limit)
                    .await
                    .map_err(storage)?,
            )))
        } else {
            Ok(to_pairs(Box::new(
                self.inner
                    .scan(full.clone()..end, limit)
                    .await
                    .map_err(storage)?,
            )))
        }
    }

    async fn commit(mut self) -> Result<()> {
        // En modo optimista, que otro haya escrito lo mismo se detecta acá: es reintentable.
        // Si falla, se deshace en el acto: un prewrite a medias deja locks que frenan a las
        // demás transacciones hasta que vence su TTL.
        match self.inner.commit().await {
            Ok(_) => Ok(()),
            Err(e) => {
                let _ = self.inner.rollback().await;
                Err(storage(e))
            }
        }
    }

    async fn rollback(mut self) -> Result<()> {
        self.inner.rollback().await.map_err(storage)
    }
}

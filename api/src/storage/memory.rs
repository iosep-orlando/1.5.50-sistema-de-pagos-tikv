//! Almacén en memoria con la misma semántica optimista que TiKV (para tests).
//!
//! Cada clave guarda una versión. Una transacción anota qué versión leyó de cada
//! clave; al hacer commit, si alguna cambió, devuelve `Conflict` y no escribe nada.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use super::{Store, StoreTxn, prefix_end};
use crate::error::{Result, RpcError};

#[derive(Default)]
struct Inner {
    data: BTreeMap<Vec<u8>, (u64, Vec<u8>)>,
    clock: u64,
}

#[derive(Clone, Default)]
pub struct MemoryStore {
    inner: Arc<Mutex<Inner>>,
}

pub struct MemoryTxn {
    inner: Arc<Mutex<Inner>>,
    /// clave → versión leída (0 = no existía)
    reads: HashMap<Vec<u8>, u64>,
    writes: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Simula que otro cliente escribe una clave (para provocar conflictos en los tests).
    pub fn external_write(&self, key: &[u8], value: &[u8]) {
        let mut g = self.inner.lock().unwrap();
        g.clock += 1;
        let v = g.clock;
        g.data.insert(key.to_vec(), (v, value.to_vec()));
    }
}

impl Store for MemoryStore {
    type Txn = MemoryTxn;
    async fn begin(&self) -> Result<MemoryTxn> {
        Ok(MemoryTxn {
            inner: self.inner.clone(),
            reads: HashMap::new(),
            writes: BTreeMap::new(),
        })
    }
}

impl StoreTxn for MemoryTxn {
    async fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(w) = self.writes.get(key) {
            return Ok(w.clone());
        }
        let g = self.inner.lock().unwrap();
        let found = g.data.get(key).cloned();
        self.reads
            .entry(key.to_vec())
            .or_insert(found.as_ref().map(|(v, _)| *v).unwrap_or(0));
        Ok(found.map(|(_, val)| val))
    }

    async fn put(&mut self, key: Vec<u8>, value: Vec<u8>) -> Result<()> {
        self.writes.insert(key, Some(value));
        Ok(())
    }

    async fn delete(&mut self, key: Vec<u8>) -> Result<()> {
        self.writes.insert(key, None);
        Ok(())
    }

    async fn scan_prefix(&mut self, prefix: &[u8], limit: u32) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let end = prefix_end(prefix);
        let g = self.inner.lock().unwrap();
        let mut merged: BTreeMap<Vec<u8>, Vec<u8>> = g
            .data
            .range(prefix.to_vec()..)
            .take_while(|(k, _)| end.is_empty() || **k < end)
            .map(|(k, (_, v))| (k.clone(), v.clone()))
            .collect();
        for (k, w) in self
            .writes
            .range(prefix.to_vec()..)
            .take_while(|(k, _)| end.is_empty() || **k < end)
        {
            match w {
                Some(v) => merged.insert(k.clone(), v.clone()),
                None => merged.remove(k),
            };
        }
        Ok(merged.into_iter().take(limit as usize).collect())
    }

    async fn commit(self) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        for (k, seen) in &self.reads {
            let now = g.data.get(k).map(|(v, _)| *v).unwrap_or(0);
            if now != *seen {
                return Err(RpcError::Conflict);
            }
        }
        for (k, w) in self.writes {
            g.clock += 1;
            let v = g.clock;
            match w {
                Some(val) => g.data.insert(k, (v, val)),
                None => g.data.remove(&k),
            };
        }
        Ok(())
    }

    async fn rollback(self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lee_lo_propio_y_confirma() {
        let s = MemoryStore::new();
        let mut t = s.begin().await.unwrap();
        t.put(b"a/1".to_vec(), b"x".to_vec()).await.unwrap();
        assert_eq!(t.get(b"a/1").await.unwrap(), Some(b"x".to_vec()));
        t.commit().await.unwrap();
        let mut t = s.begin().await.unwrap();
        assert_eq!(t.get(b"a/1").await.unwrap(), Some(b"x".to_vec()));
    }

    #[tokio::test]
    async fn conflicto_si_otro_escribio_lo_leido() {
        let s = MemoryStore::new();
        let mut t = s.begin().await.unwrap();
        t.get(b"saldo").await.unwrap();
        s.external_write(b"saldo", b"10");
        t.put(b"saldo".to_vec(), b"5".to_vec()).await.unwrap();
        assert!(matches!(t.commit().await, Err(RpcError::Conflict)));
        let mut t = s.begin().await.unwrap();
        assert_eq!(
            t.get(b"saldo").await.unwrap(),
            Some(b"10".to_vec()),
            "el commit fallido no escribió"
        );
    }

    #[tokio::test]
    async fn scan_por_prefijo_con_escrituras_y_borrados_propios() {
        let s = MemoryStore::new();
        s.external_write(b"tip/a", b"");
        s.external_write(b"tip/b", b"");
        s.external_write(b"tx/a", b"");
        let mut t = s.begin().await.unwrap();
        t.delete(b"tip/a".to_vec()).await.unwrap();
        t.put(b"tip/c".to_vec(), vec![]).await.unwrap();
        let keys: Vec<_> = t
            .scan_prefix(b"tip/", 10)
            .await
            .unwrap()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(keys, vec![b"tip/b".to_vec(), b"tip/c".to_vec()]);
        assert_eq!(t.scan_prefix(b"tip/", 1).await.unwrap().len(), 1);
        t.rollback().await.unwrap();
    }
}

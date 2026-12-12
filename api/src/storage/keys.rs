//! Esquema de claves de TiKV. Todo cuelga de un prefijo, así se puede recorrer por rango.
//!
//! | Clave                         | Valor                         |
//! |-------------------------------|-------------------------------|
//! | `acct/<dirección>`            | JSON de la cuenta             |
//! | `tx/<hash>`                   | JSON de la transacción        |
//! | `tip/<hash>`                  | vacío: la tx es un tip del DAG|
//! | `hist/<dirección>/<orden>`    | hash (historial, más nueva primero) |
//! | `feed/<orden>`                | hash (todas, más nueva primero) |
//! | `meta/stats`, `meta/genesis`  | contadores, marca de génesis  |

use crate::crypto::{Address, Hash};

pub const TIP_PREFIX: &[u8] = b"tip/";
pub const FEED_PREFIX: &[u8] = b"feed/";
pub const STATS: &[u8] = b"meta/stats";
pub const GENESIS: &[u8] = b"meta/genesis";

pub fn account(a: &Address) -> Vec<u8> {
    format!("acct/{}", hex::encode(a)).into_bytes()
}

pub fn tx(h: &Hash) -> Vec<u8> {
    format!("tx/{}", hex::encode(h)).into_bytes()
}

pub fn tip(h: &Hash) -> Vec<u8> {
    format!("tip/{}", hex::encode(h)).into_bytes()
}

/// Orden descendente: `u64::MAX - ms` en 20 dígitos hace que la más nueva quede primera
/// en un recorrido ascendente; el hash desempata.
fn order(ms: u64, h: &Hash) -> String {
    format!("{:020}/{}", u64::MAX - ms, hex::encode(&h[..8]))
}

pub fn history_prefix(a: &Address) -> Vec<u8> {
    format!("hist/{}/", hex::encode(a)).into_bytes()
}

pub fn history(a: &Address, ms: u64, h: &Hash) -> Vec<u8> {
    let mut k = history_prefix(a);
    k.extend_from_slice(order(ms, h).as_bytes());
    k
}

pub fn feed(ms: u64, h: &Hash) -> Vec<u8> {
    let mut k = FEED_PREFIX.to_vec();
    k.extend_from_slice(order(ms, h).as_bytes());
    k
}

/// Hash de un `tip/<hash>` recorrido por prefijo.
pub fn hash_from_tip_key(k: &[u8]) -> Option<Hash> {
    let hex = k.strip_prefix(TIP_PREFIX)?;
    hex::decode(hex).ok()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_orden_pone_lo_nuevo_primero() {
        let a = [1u8; 20];
        let viejo = history(&a, 1_000, &[0; 32]);
        let nuevo = history(&a, 2_000, &[0; 32]);
        assert!(nuevo < viejo);
        assert!(nuevo.starts_with(&history_prefix(&a)));
        assert!(feed(5, &[1; 32]).starts_with(FEED_PREFIX));
    }

    #[test]
    fn tip_ida_y_vuelta() {
        assert_eq!(hash_from_tip_key(&tip(&[7; 32])), Some([7; 32]));
        assert_eq!(hash_from_tip_key(b"tip/zz"), None);
    }
}

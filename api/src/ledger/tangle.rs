//! El TANGLE: un DAG donde cada transacción confirmada aprueba a dos anteriores.
//!
//! - Un **tip** es una transacción confirmada que todavía nadie citó como padre.
//! - Una transacción nueva cita dos padres (en general, tips): así cada pago
//!   "valida" a dos anteriores, en vez de agruparse en bloques.
//! - Al confirmarse, sus padres dejan de ser tips y ella pasa a serlo.

use crate::crypto::{Hash, hex0x};
use crate::error::{Result, RpcError};
use crate::model::{Status, Transaction};
use crate::storage::{StoreTxn, get_json, keys, put_json};

/// Los padres tienen que existir, estar confirmados y ser distintos.
pub async fn check_parents<T: StoreTxn>(t: &mut T, parents: &[Hash; 2]) -> Result<()> {
    if parents[0] == parents[1] {
        return Err(RpcError::BadParent(
            "los dos padres son la misma transacción".into(),
        ));
    }
    for p in parents {
        let parent: Option<Transaction> = get_json(t, &keys::tx(p)).await?;
        match parent {
            None => return Err(RpcError::BadParent(format!("{} no existe", hex0x(p)))),
            Some(tx) if tx.status != Status::Confirmed => {
                return Err(RpcError::BadParent(format!(
                    "{} está {}: solo se aprueban confirmadas",
                    hex0x(p),
                    tx.status.as_str()
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Engancha una transacción que se confirma: sus padres ganan una aprobación y dejan de ser tips.
pub async fn attach<T: StoreTxn>(t: &mut T, tx: &Transaction) -> Result<()> {
    for p in &tx.parents {
        let mut parent: Transaction = get_json(t, &keys::tx(p))
            .await?
            .ok_or_else(|| RpcError::BadParent(hex0x(p)))?;
        parent.approvals += 1;
        put_json(t, keys::tx(p), &parent).await?;
        t.delete(keys::tip(p)).await?;
    }
    t.put(keys::tip(&tx.hash), Vec::new()).await
}

pub async fn tips<T: StoreTxn>(t: &mut T, limit: u32) -> Result<Vec<Hash>> {
    Ok(t.scan_prefix(keys::TIP_PREFIX, limit)
        .await?
        .iter()
        .filter_map(|(k, _)| keys::hash_from_tip_key(k))
        .collect())
}

/// Dos padres para la próxima transacción, con algo de azar (como la caminata aleatoria
/// de IOTA): uno de los tips y otro tip o, si no hay más, una de las confirmadas recientes.
/// Sin azar, con pagos de a uno el DAG degenera en una cadena.
pub async fn suggest_parents<T: StoreTxn>(
    t: &mut T,
    tips: &[Hash],
    seed: u64,
) -> Result<Vec<Hash>> {
    let mut rand = XorShift(seed | 1);
    let mut out = Vec::with_capacity(2);
    if !tips.is_empty() {
        out.push(tips[rand.below(tips.len())]);
    }
    let other_tips: Vec<Hash> = tips.iter().copied().filter(|h| !out.contains(h)).collect();
    if !other_tips.is_empty() {
        out.push(other_tips[rand.below(other_tips.len())]);
        return Ok(out);
    }
    let mut recent = Vec::new();
    for (_, h) in t.scan_prefix(keys::FEED_PREFIX, 40).await? {
        let Ok(h) = <Hash>::try_from(h.as_slice()) else {
            continue;
        };
        if out.contains(&h) {
            continue;
        }
        let tx: Option<Transaction> = get_json(t, &keys::tx(&h)).await?;
        if tx.is_some_and(|tx| tx.status == Status::Confirmed) {
            recent.push(h);
            if recent.len() == 10 {
                break;
            }
        }
    }
    if !recent.is_empty() {
        out.push(recent[rand.below(recent.len())]);
    }
    Ok(out)
}

/// Generador pseudoaleatorio mínimo: alcanza para repartir aprobaciones, no es criptográfico.
struct XorShift(u64);

impl XorShift {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

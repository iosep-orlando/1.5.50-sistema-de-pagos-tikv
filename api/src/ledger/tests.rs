//! Reglas del ledger contra el almacén en memoria (misma semántica optimista que TiKV).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use k256::ecdsa::SigningKey;

use super::*;
use crate::crypto::testing::{address, key, sign};
use crate::model::transaction::testing::signed;
use crate::model::{Unsigned, ZERO_HASH};
use crate::storage::memory::{MemoryStore, MemoryTxn};

struct World {
    ledger: Ledger<MemoryStore>,
    now: Arc<AtomicU64>,
    alice: SigningKey,
    bob: SigningKey,
}

fn world() -> World {
    let now = Arc::new(AtomicU64::new(1_000_000));
    let n = now.clone();
    let ledger = Ledger::new(
        MemoryStore::new(),
        Config::default(),
        Arc::new(move || n.load(Ordering::SeqCst)),
    );
    World {
        ledger,
        now,
        alice: key(1),
        bob: key(2),
    }
}

impl World {
    async fn genesis(&self) {
        assert!(
            self.ledger
                .ensure_genesis(&[(address(&self.alice), 1000), (address(&self.bob), 50)])
                .await
                .unwrap()
        );
    }

    async fn suggested(&self) -> [Hash; 2] {
        let v = self.ledger.tips(10).await.unwrap();
        let s: Vec<Hash> = v["suggested"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| crate::crypto::parse_fixed(h.as_str().unwrap(), "h").unwrap())
            .collect();
        [s[0], s[1]]
    }

    async fn pay(&self, from: &SigningKey, to: &SigningKey, value: u128) -> Result<Hash> {
        let nonce = self.ledger.account(&address(from)).await?.nonce;
        let parents = self.suggested().await;
        let ts = self.now.load(Ordering::SeqCst);
        self.ledger
            .send_raw(&signed(from, address(to), value, nonce, parents, ts))
            .await
    }

    async fn approve(&self, signer: &SigningKey, action: &str, h: &Hash) -> Result<Value> {
        let sig = sign(signer, &eip191_hash(&format!("{action} {}", hex0x(h))));
        if action == "confirm" {
            self.ledger.confirm(h, &sig).await
        } else {
            self.ledger.cancel(h, &sig).await
        }
    }

    async fn balance(&self, k: &SigningKey) -> u128 {
        self.ledger.account(&address(k)).await.unwrap().balance
    }
}

#[tokio::test]
async fn genesis_una_sola_vez() {
    let w = world();
    w.genesis().await;
    assert!(
        !w.ledger
            .ensure_genesis(&[(address(&w.alice), 1)])
            .await
            .unwrap(),
        "segunda vez no hace nada"
    );
    assert_eq!(w.balance(&w.alice).await, 1000);
    let stats = w.ledger.stats().await.unwrap();
    assert_eq!(stats["tips"], 2);
    assert_eq!(stats["accounts"], 2);
}

#[tokio::test]
async fn pago_aprobado_mueve_el_dinero_y_entra_al_tangle() {
    let w = world();
    w.genesis().await;
    let parents = w.suggested().await;
    let h = w.pay(&w.alice, &w.bob, 300).await.unwrap();

    // Pendiente: el dinero todavía no se movió.
    assert_eq!(w.balance(&w.alice).await, 1000);
    assert_eq!(
        w.ledger.account(&address(&w.alice)).await.unwrap().pending,
        Some(h)
    );
    assert_eq!(w.ledger.stats().await.unwrap()["pending"], 1);

    let tx = w.approve(&w.alice, "confirm", &h).await.unwrap();
    assert_eq!(tx["status"], "confirmed");
    assert_eq!(w.balance(&w.alice).await, 700);
    assert_eq!(w.balance(&w.bob).await, 350);

    let alice = w.ledger.account(&address(&w.alice)).await.unwrap();
    assert_eq!(
        alice.nonce, h,
        "el nonce pasa a ser el hash de la última confirmada"
    );
    assert_eq!(alice.pending, None);
    assert_eq!(alice.sent, 1);

    // TANGLE: los dos génesis dejan de ser tips y ganan una aprobación; el pago es el único tip.
    let tips = w.ledger.tips(10).await.unwrap();
    assert_eq!(tips["tips"], serde_json::json!([hex0x(&h)]));
    for p in parents {
        assert_eq!(
            w.ledger.transaction(&p).await.unwrap().unwrap().approvals,
            1
        );
    }
    let stats = w.ledger.stats().await.unwrap();
    assert_eq!(
        (
            stats["confirmed"].as_u64(),
            stats["pending"].as_u64(),
            stats["volume"].as_str()
        ),
        (Some(1), Some(0), Some("300"))
    );
}

#[tokio::test]
async fn con_un_solo_tip_sugiere_tambien_una_confirmada_anterior() {
    let w = world();
    w.genesis().await;
    let h = w.pay(&w.alice, &w.bob, 1).await.unwrap();
    w.approve(&w.alice, "confirm", &h).await.unwrap();
    let s = w.suggested().await;
    assert_eq!(s[0], h, "el único tip va siempre");
    assert_ne!(s[1], h);
    assert_eq!(
        w.ledger.transaction(&s[1]).await.unwrap().unwrap().status,
        Status::Confirmed
    );
    // Y con esos padres el siguiente pago es válido.
    let h2 = w.pay(&w.bob, &w.alice, 1).await.unwrap();
    w.approve(&w.bob, "confirm", &h2).await.unwrap();
}

#[tokio::test]
async fn con_varios_tips_sugiere_dos_distintos_y_no_siempre_los_mismos() {
    let w = world();
    w.genesis().await;
    let mut seen = std::collections::HashSet::new();
    for i in 0..20 {
        w.now.store(1_000_000 + i * 7919, Ordering::SeqCst);
        let s = w.suggested().await;
        assert_ne!(s[0], s[1]);
        seen.insert(s);
    }
    assert!(seen.len() > 1, "el orden de los dos génesis varía");
}

#[tokio::test]
async fn el_nonce_encadena_los_pagos_de_cada_cuenta() {
    let w = world();
    w.genesis().await;
    let h1 = w.pay(&w.alice, &w.bob, 10).await.unwrap();
    w.approve(&w.alice, "confirm", &h1).await.unwrap();
    // Reusar el nonce viejo (cero) es repetir un pago: se rechaza.
    let parents = w.suggested().await;
    let replay = signed(&w.alice, address(&w.bob), 10, ZERO_HASH, parents, 2);
    assert!(matches!(
        w.ledger.send_raw(&replay).await,
        Err(RpcError::BadNonce { .. })
    ));
    // Con el hash de la anterior, pasa.
    let ok = signed(&w.alice, address(&w.bob), 10, h1, parents, 3);
    assert!(w.ledger.send_raw(&ok).await.is_ok());
}

#[tokio::test]
async fn una_pendiente_bloquea_la_siguiente_hasta_cancelarla() {
    let w = world();
    w.genesis().await;
    let h = w.pay(&w.alice, &w.bob, 10).await.unwrap();
    assert!(matches!(
        w.pay(&w.alice, &w.bob, 5).await,
        Err(RpcError::PendingExists(_))
    ));

    let tx = w.approve(&w.alice, "cancel", &h).await.unwrap();
    assert_eq!(tx["status"], "cancelled");
    assert_eq!(w.balance(&w.alice).await, 1000, "cancelar no mueve dinero");
    assert!(
        w.pay(&w.alice, &w.bob, 5).await.is_ok(),
        "después de cancelar se puede enviar otra"
    );
    assert!(
        matches!(w.approve(&w.alice, "confirm", &h).await, Err(RpcError::NotPending(s)) if s == "cancelled")
    );
    assert_eq!(w.ledger.stats().await.unwrap()["cancelled"], 1);
}

#[tokio::test]
async fn una_pendiente_vencida_se_cancela_sola() {
    let w = world();
    w.genesis().await;
    let h = w.pay(&w.alice, &w.bob, 10).await.unwrap();
    w.now
        .fetch_add(w.ledger.config().pending_ttl_ms, Ordering::SeqCst);
    assert!(w.pay(&w.alice, &w.bob, 5).await.is_ok());
    assert_eq!(
        w.ledger.transaction(&h).await.unwrap().unwrap().status,
        Status::Cancelled
    );
}

#[tokio::test]
async fn solo_el_emisor_puede_confirmar_o_cancelar() {
    let w = world();
    w.genesis().await;
    let h = w.pay(&w.alice, &w.bob, 10).await.unwrap();
    assert!(matches!(
        w.approve(&w.bob, "confirm", &h).await,
        Err(RpcError::Unauthorized(_))
    ));
    assert!(matches!(
        w.approve(&w.bob, "cancel", &h).await,
        Err(RpcError::Unauthorized(_))
    ));
    // Una firma de "cancel" no sirve para confirmar.
    let wrong = sign(&w.alice, &eip191_hash(&format!("cancel {}", hex0x(&h))));
    assert!(matches!(
        w.ledger.confirm(&h, &wrong).await,
        Err(RpcError::Unauthorized(_))
    ));
    assert!(matches!(
        w.approve(&w.alice, "confirm", &[9; 32]).await,
        Err(RpcError::NotFound(_))
    ));
}

#[tokio::test]
async fn validaciones_al_recibir() {
    let w = world();
    w.genesis().await;
    let p = w.suggested().await;
    let a = &w.alice;
    let ledger = &w.ledger;
    let send = |raw: Vec<u8>| async move { ledger.send_raw(&raw).await };

    assert!(matches!(
        send(signed(a, address(&w.bob), 5000, ZERO_HASH, p, 1)).await,
        Err(RpcError::InsufficientFunds {
            balance: 1000,
            value: 5000
        })
    ));
    assert!(
        matches!(
            send(signed(&key(3), address(a), 1, ZERO_HASH, p, 1)).await,
            Err(RpcError::InsufficientFunds { balance: 0, .. })
        ),
        "cuenta sin fondos"
    );
    assert!(
        matches!(
            send(signed(a, address(&w.bob), 0, ZERO_HASH, p, 1)).await,
            Err(RpcError::Rejected(_))
        ),
        "monto 0"
    );
    assert!(
        matches!(
            send(signed(a, address(a), 5, ZERO_HASH, p, 1)).await,
            Err(RpcError::Rejected(_))
        ),
        "a sí misma"
    );
    assert!(
        matches!(
            send(signed(a, address(&w.bob), 5, ZERO_HASH, [p[0], p[0]], 1)).await,
            Err(RpcError::BadParent(_))
        ),
        "padres repetidos"
    );
    assert!(
        matches!(
            send(signed(a, address(&w.bob), 5, ZERO_HASH, [p[0], [7; 32]], 1)).await,
            Err(RpcError::BadParent(_))
        ),
        "padre inexistente"
    );

    // Un padre pendiente no se puede aprobar.
    let pend = w.pay(&w.bob, a, 1).await.unwrap();
    assert!(
        matches!(send(signed(a, address(&w.bob), 5, ZERO_HASH, [p[0], pend], 1)).await, Err(RpcError::BadParent(m)) if m.contains("pending"))
    );

    // Otra red.
    let u = Unsigned {
        chain_id: 1,
        from: address(a),
        to: address(&w.bob),
        value: 1,
        nonce: ZERO_HASH,
        parents: p,
        timestamp: 1,
    };
    let sig: [u8; 65] = sign(a, &u.signing_hash()).try_into().unwrap();
    assert!(
        matches!(send(u.encode_signed(&sig)).await, Err(RpcError::Rejected(m)) if m.contains("chainId"))
    );

    // La misma transacción dos veces.
    let raw = signed(a, address(&w.bob), 5, ZERO_HASH, p, 77);
    w.ledger.send_raw(&raw).await.unwrap();
    assert!(w.ledger.send_raw(&raw).await.is_err());
}

#[tokio::test]
async fn historial_por_cuenta_y_global_mas_nuevo_primero() {
    let w = world();
    w.genesis().await;
    let h1 = w.pay(&w.alice, &w.bob, 1).await.unwrap();
    w.approve(&w.alice, "confirm", &h1).await.unwrap();
    w.now.fetch_add(10, Ordering::SeqCst);
    let h2 = w.pay(&w.bob, &w.alice, 1).await.unwrap();

    let of_alice: Vec<Hash> = w
        .ledger
        .transactions(Some(&address(&w.alice)), 10)
        .await
        .unwrap()
        .iter()
        .map(|t| t.hash)
        .collect();
    assert_eq!(of_alice, vec![h2, h1]);
    let all = w.ledger.transactions(None, 10).await.unwrap();
    assert_eq!(all[0].hash, h2);
    assert_eq!(all.len(), 4, "2 pagos + 2 génesis");
    assert_eq!(w.ledger.transactions(None, 1).await.unwrap().len(), 1);
}

/// Almacén que hace fallar los primeros `commit` con un conflicto, como TiKV cuando dos
/// escriben lo mismo, y opcionalmente las primeras lecturas (el lock de otra transacción).
#[derive(Clone)]
struct FlakyStore {
    inner: MemoryStore,
    conflicts_left: Arc<AtomicU32>,
    read_conflicts_left: Arc<AtomicU32>,
}

struct FlakyTxn {
    inner: MemoryTxn,
    conflicts_left: Arc<AtomicU32>,
    read_conflicts_left: Arc<AtomicU32>,
}

fn take(counter: &AtomicU32) -> bool {
    counter
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
        .is_ok()
}

impl Store for FlakyStore {
    type Txn = FlakyTxn;
    async fn begin(&self) -> Result<FlakyTxn> {
        Ok(FlakyTxn {
            inner: self.inner.begin().await?,
            conflicts_left: self.conflicts_left.clone(),
            read_conflicts_left: self.read_conflicts_left.clone(),
        })
    }
}

impl StoreTxn for FlakyTxn {
    async fn get(&mut self, k: &[u8]) -> Result<Option<Vec<u8>>> {
        if take(&self.read_conflicts_left) {
            return Err(RpcError::Conflict);
        }
        self.inner.get(k).await
    }
    async fn put(&mut self, k: Vec<u8>, v: Vec<u8>) -> Result<()> {
        self.inner.put(k, v).await
    }
    async fn delete(&mut self, k: Vec<u8>) -> Result<()> {
        self.inner.delete(k).await
    }
    async fn scan_prefix(&mut self, p: &[u8], l: u32) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.inner.scan_prefix(p, l).await
    }
    async fn commit(self) -> Result<()> {
        if take(&self.conflicts_left) {
            return Err(RpcError::Conflict);
        }
        self.inner.commit().await
    }
    async fn rollback(self) -> Result<()> {
        self.inner.rollback().await
    }
}

#[tokio::test]
async fn un_conflicto_de_escritura_se_reintenta_y_demasiados_se_informan() {
    let store = FlakyStore {
        inner: MemoryStore::new(),
        conflicts_left: Arc::new(AtomicU32::new(2)),
        read_conflicts_left: Arc::new(AtomicU32::new(0)),
    };
    let ledger = Ledger::new(store.clone(), Config::default(), Arc::new(|| 1));
    assert!(
        ledger.ensure_genesis(&[([1; 20], 5)]).await.unwrap(),
        "pasa al tercer intento"
    );
    assert_eq!(ledger.account(&[1; 20]).await.unwrap().balance, 5);

    store.conflicts_left.store(100, Ordering::SeqCst);
    let ledger = Ledger::new(
        FlakyStore {
            inner: MemoryStore::new(),
            conflicts_left: store.conflicts_left.clone(),
            read_conflicts_left: Arc::new(AtomicU32::new(0)),
        },
        Config::default(),
        Arc::new(|| 1),
    );
    assert!(matches!(
        ledger.ensure_genesis(&[]).await,
        Err(RpcError::Conflict)
    ));
}

#[tokio::test]
async fn una_lectura_trabada_por_un_lock_tambien_se_reintenta() {
    // Bug real: con envíos simultáneos, TiKV devolvía "Failed to resolve lock" al leer y
    // `retry!` solo reintentaba los conflictos del commit, así que el pago fallaba.
    let store = FlakyStore {
        inner: MemoryStore::new(),
        conflicts_left: Arc::new(AtomicU32::new(0)),
        read_conflicts_left: Arc::new(AtomicU32::new(3)),
    };
    let ledger = Ledger::new(store.clone(), Config::default(), Arc::new(|| 1));
    ledger.ensure_genesis(&[([1; 20], 5)]).await.unwrap();
    store.read_conflicts_left.store(2, Ordering::SeqCst);
    assert_eq!(ledger.account(&[1; 20]).await.unwrap().balance, 5);
    assert_eq!(store.read_conflicts_left.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn conflicto_real_entre_dos_transacciones() {
    // Dos lecturas del mismo saldo y dos escrituras: la segunda en confirmar pierde.
    let s = MemoryStore::new();
    s.external_write(b"acct/x", b"1");
    let mut t1 = s.begin().await.unwrap();
    let mut t2 = s.begin().await.unwrap();
    t1.get(b"acct/x").await.unwrap();
    t2.get(b"acct/x").await.unwrap();
    t1.put(b"acct/x".to_vec(), b"2".to_vec()).await.unwrap();
    t2.put(b"acct/x".to_vec(), b"3".to_vec()).await.unwrap();
    t1.commit().await.unwrap();
    assert!(matches!(t2.commit().await, Err(RpcError::Conflict)));
}

/// El mismo flujo contra TiKV de verdad. Se activa con `TIKV_TEST_PD=127.0.0.1:2379`;
/// escribe bajo un prefijo único para no tocar los datos de la API.
#[tokio::test]
async fn flujo_completo_contra_tikv_real() {
    let Ok(pd) = std::env::var("TIKV_TEST_PD") else {
        eprintln!("TIKV_TEST_PD no está definida: test contra TiKV omitido");
        return;
    };
    let ns = format!(
        "test-{}/",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let store = crate::storage::tikv::TikvStore::connect(vec![pd])
        .await
        .unwrap()
        .with_namespace(&ns);
    let now = Arc::new(AtomicU64::new(5_000));
    let n = now.clone();
    let ledger = Ledger::new(
        store,
        Config::default(),
        Arc::new(move || n.load(Ordering::SeqCst)),
    );
    let (alice, bob) = (key(11), key(12));
    assert!(
        ledger
            .ensure_genesis(&[(address(&alice), 100)])
            .await
            .unwrap()
    );

    let tips = ledger.tips(10).await.unwrap();
    let p: Vec<Hash> = tips["suggested"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| crate::crypto::parse_fixed(h.as_str().unwrap(), "h").unwrap())
        .collect();
    let h = ledger
        .send_raw(&signed(
            &alice,
            address(&bob),
            40,
            ZERO_HASH,
            [p[0], p[1]],
            1,
        ))
        .await
        .unwrap();
    let sig = sign(&alice, &eip191_hash(&format!("confirm {}", hex0x(&h))));
    ledger.confirm(&h, &sig).await.unwrap();

    assert_eq!(ledger.account(&address(&alice)).await.unwrap().balance, 60);
    assert_eq!(ledger.account(&address(&bob)).await.unwrap().balance, 40);
    assert_eq!(
        ledger.tips(10).await.unwrap()["tips"],
        serde_json::json!([hex0x(&h)])
    );
    assert_eq!(
        ledger.transactions(Some(&address(&bob)), 10).await.unwrap()[0].hash,
        h
    );
}

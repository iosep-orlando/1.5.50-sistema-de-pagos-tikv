//! El servidor HTTP entero (router + métodos + ledger en memoria), como lo ve la web.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::methods::METHODS;
use super::server::router;
use crate::crypto::testing::{address, key, sign};
use crate::crypto::{eip191_hash, hex0x};
use crate::ledger::{Config, Ledger};
use crate::model::ZERO_HASH;
use crate::model::transaction::testing::signed;
use crate::storage::memory::MemoryStore;

async fn app() -> axum::Router {
    let ledger = Ledger::new(MemoryStore::new(), Config::default(), Arc::new(|| 1_000));
    ledger
        .ensure_genesis(&[(address(&key(1)), 500)])
        .await
        .unwrap();
    router(Arc::new(ledger))
}

async fn post(app: &axum::Router, body: &str) -> (StatusCode, Value) {
    let req = Request::post("/")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
    )
}

async fn call(app: &axum::Router, method: &str, params: Value) -> Value {
    post(
        app,
        &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string(),
    )
    .await
    .1
}

#[tokio::test]
async fn flujo_de_pago_por_json_rpc() {
    let app = app().await;
    let (alice, bob) = (key(1), key(2));
    assert_eq!(
        call(&app, "eth_chainId", json!([])).await["result"],
        "0x539"
    );
    assert_eq!(
        call(
            &app,
            "eth_getBalance",
            json!([hex0x(&address(&alice)), "latest"])
        )
        .await["result"],
        "0x1f4"
    );

    let tips = call(&app, "payment_getTips", json!([])).await;
    let p: Vec<[u8; 32]> = tips["result"]["suggested"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| crate::crypto::parse_fixed(h.as_str().unwrap(), "h").unwrap())
        .collect();
    let raw = signed(&alice, address(&bob), 200, ZERO_HASH, [p[0], p[1]], 1);
    let sent = call(&app, "eth_sendRawTransaction", json!([hex0x(&raw)])).await;
    let hash = sent["result"].as_str().unwrap().to_string();

    let tx = call(&app, "eth_getTransactionByHash", json!([hash])).await;
    assert_eq!(tx["result"]["status"], "pending");
    assert_eq!(tx["result"]["value"], "200");

    let h: [u8; 32] = crate::crypto::parse_fixed(&hash, "h").unwrap();
    let sig = hex0x(&sign(
        &alice,
        &eip191_hash(&format!("confirm {}", hex0x(&h))),
    ));
    let ok = call(
        &app,
        "payment_confirmTransaction",
        json!([{ "hash": hash, "signature": sig }]),
    )
    .await;
    assert_eq!(ok["result"]["status"], "confirmed");

    assert_eq!(
        call(&app, "eth_getBalance", json!([hex0x(&address(&bob))])).await["result"],
        "0xc8"
    );
    assert_eq!(
        call(
            &app,
            "eth_getTransactionCount",
            json!([hex0x(&address(&alice))])
        )
        .await["result"],
        "0x1"
    );
    assert_eq!(
        call(&app, "eth_blockNumber", json!([])).await["result"],
        "0x1"
    );
    let acct = call(&app, "payment_getAccount", json!([hex0x(&address(&alice))])).await;
    assert_eq!(acct["result"]["nonce"], hash);
    let list = call(
        &app,
        "payment_getTransactions",
        json!([{ "address": hex0x(&address(&bob)), "limit": 5 }]),
    )
    .await;
    assert_eq!(list["result"][0]["hash"], hash);
    let stats = call(&app, "payment_getTangleStats", json!([])).await;
    assert_eq!(stats["result"]["confirmed"], 1);
    // Los métodos payment_* también aceptan el objeto directo en vez de una lista.
    let again = call(
        &app,
        "payment_cancelTransaction",
        json!({ "hash": hash, "signature": sig }),
    )
    .await;
    assert_eq!(
        again["error"]["code"], -32008,
        "firma de confirm no sirve para cancelar"
    );
}

#[tokio::test]
async fn errores_con_sus_codigos() {
    let app = app().await;
    assert_eq!(post(&app, "{no es json").await.1["error"]["code"], -32700);
    assert_eq!(
        post(&app, r#"{"id":1,"method":"eth_chainId"}"#).await.1["error"]["code"],
        -32600,
        "falta jsonrpc"
    );
    assert_eq!(
        post(&app, r#"{"jsonrpc":"2.0","id":1}"#).await.1["error"]["code"],
        -32600,
        "falta method"
    );
    assert_eq!(
        post(&app, r#"{"jsonrpc":"2.0","id":1,"method":"x","params":3}"#)
            .await
            .1["error"]["code"],
        -32600
    );
    assert_eq!(
        post(&app, "[]").await.1["error"]["code"],
        -32600,
        "lote vacío"
    );
    assert_eq!(
        call(&app, "eth_mining", json!([])).await["error"]["code"],
        -32601
    );
    assert_eq!(
        call(&app, "eth_getBalance", json!([])).await["error"]["code"],
        -32602
    );
    assert_eq!(
        call(&app, "eth_sendRawTransaction", json!(["0xzz"])).await["error"]["code"],
        -32602
    );
    assert_eq!(
        call(&app, "eth_sendRawTransaction", json!(["0xc0"])).await["error"]["code"],
        -32602
    );
    assert_eq!(
        call(&app, "payment_confirmTransaction", json!([])).await["error"]["code"],
        -32602
    );
    assert_eq!(
        call(
            &app,
            "payment_confirmTransaction",
            json!([{ "hash": hex0x(&[1; 32]) }])
        )
        .await["error"]["code"],
        -32602
    );
    assert_eq!(
        call(&app, "eth_getTransactionByHash", json!([hex0x(&[1; 32])])).await["result"],
        Value::Null
    );
}

#[tokio::test]
async fn lote_y_notificaciones() {
    let app = app().await;
    let (_, batch) = post(&app, r#"[{"jsonrpc":"2.0","id":"a","method":"eth_chainId"},{"jsonrpc":"2.0","method":"eth_chainId"},{"jsonrpc":"2.0","id":"b","method":"nada"}]"#).await;
    let batch = batch.as_array().unwrap();
    assert_eq!(
        batch.len(),
        2,
        "la notificación (sin id) no lleva respuesta"
    );
    assert_eq!(batch[0]["id"], "a");
    assert_eq!(batch[1]["error"]["code"], -32601);
    let (status, body) = post(&app, r#"{"jsonrpc":"2.0","method":"eth_chainId"}"#).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
}

#[tokio::test]
async fn salud_y_lista_de_metodos() {
    let app = app().await;
    let r = app
        .clone()
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = app
        .clone()
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let v: Value =
        serde_json::from_slice(&r.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v["methods"].as_array().unwrap().len(), 12);
    assert_eq!(METHODS.len(), 12);
}

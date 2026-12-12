//! Servidor HTTP: `POST /` con JSON-RPC (suelto o en lote), `GET /health` y `GET /`.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::Value;
use tower_http::cors::CorsLayer;

use super::{methods, parse_request, response};
use crate::error::RpcError;
use crate::ledger::Ledger;
use crate::storage::Store;

pub fn router<S: Store>(ledger: Arc<Ledger<S>>) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Json(methods::describe()) }).post(rpc::<S>),
        )
        .route("/rpc", axum::routing::post(rpc::<S>))
        .route("/health", get(health::<S>))
        // La web corre en otro origen (localhost:3000): el navegador necesita CORS.
        .layer(CorsLayer::permissive())
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(ledger)
}

async fn health<S: Store>(State(ledger): State<Arc<Ledger<S>>>) -> impl IntoResponse {
    match ledger.stats().await {
        Ok(_) => (StatusCode::OK, "ok".to_string()),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, e.to_string()),
    }
}

async fn handle_one<S: Store>(ledger: &Ledger<S>, v: &Value) -> Option<Value> {
    let is_notification = v.is_object() && v.get("id").is_none();
    let out = match parse_request(v) {
        Err((id, e)) => response(id, Err(e)),
        Ok((id, method, params)) => {
            let result = methods::call(ledger, &method, &params).await;
            if let Err(e) = &result {
                tracing::info!(%method, code = e.code(), error = %e, "rpc con error");
            }
            response(id, result)
        }
    };
    (!is_notification).then_some(out)
}

async fn rpc<S: Store>(State(ledger): State<Arc<Ledger<S>>>, body: Bytes) -> impl IntoResponse {
    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return Json(response(Value::Null, Err(RpcError::Parse(e.to_string()))))
                .into_response();
        }
    };
    match parsed {
        Value::Array(batch) if batch.is_empty() => Json(response(
            Value::Null,
            Err(RpcError::InvalidRequest("lote vacío".into())),
        ))
        .into_response(),
        Value::Array(batch) => {
            let mut out = Vec::with_capacity(batch.len());
            for item in batch.iter().take(100) {
                if let Some(r) = handle_one(&ledger, item).await {
                    out.push(r);
                }
            }
            Json(Value::Array(out)).into_response()
        }
        single => match handle_one(&ledger, &single).await {
            Some(r) => Json(r).into_response(),
            None => StatusCode::NO_CONTENT.into_response(),
        },
    }
}

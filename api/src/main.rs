//! Arranca la API: conecta a TiKV (vía PD), crea el génesis si hace falta y escucha en :8545.

use std::sync::Arc;

use payment_api::config::Settings;
use payment_api::ledger::{Config, Ledger, system_clock};
use payment_api::rpc;
use payment_api::storage::tikv::TikvStore;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tikv_client=warn".into()),
        )
        .init();
    if let Err(e) = run().await {
        tracing::error!("{e}");
        std::process::exit(1);
    }
}

async fn run() -> payment_api::error::Result<()> {
    let s = Settings::from_env()?;
    tracing::info!(pd = ?s.pd_endpoints, "conectando a TiKV");
    // PD puede tardar unos segundos en estar listo al levantar docker compose: reintentar.
    let mut wait = 1;
    let store = loop {
        match TikvStore::connect(s.pd_endpoints.clone()).await {
            Ok(st) => break st,
            Err(e) if wait <= 32 => {
                tracing::warn!("{e}; reintento en {wait} s");
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                wait *= 2;
            }
            Err(e) => return Err(e),
        }
    };
    let ledger = Arc::new(Ledger::new(
        store,
        Config {
            chain_id: s.chain_id,
            ..Config::default()
        },
        system_clock(),
    ));
    if ledger.ensure_genesis(&s.genesis).await? {
        tracing::info!(cuentas = s.genesis.len(), "génesis creado");
    }
    let listener = tokio::net::TcpListener::bind(s.rpc_addr)
        .await
        .map_err(|e| payment_api::error::RpcError::Storage(e.to_string()))?;
    tracing::info!("JSON-RPC en http://{}", s.rpc_addr);
    axum::serve(listener, rpc::server::router(ledger))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| payment_api::error::RpcError::Storage(e.to_string()))
}

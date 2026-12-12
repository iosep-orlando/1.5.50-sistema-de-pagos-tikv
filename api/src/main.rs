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

/// Conecta y crea el génesis, esperando a que TiKV esté listo de verdad.
///
/// Con docker compose los contenedores arrancan casi juntos: PD puede responder antes de
/// que TiKV haya inicializado el clúster ("cluster is not bootstrapped"), y en ese estado
/// tikv-client 0.3 incluso entra en pánico (un `unwrap()` en `None`). Cada intento corre
/// en su propia tarea para que un pánico de la librería sea un intento fallido más y no
/// tire abajo el proceso. Se reintenta cada 2 s durante hasta 2 minutos.
async fn connect_and_bootstrap(s: &Settings) -> payment_api::error::Result<Ledger<TikvStore>> {
    const ATTEMPTS: u32 = 60;
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        let (pd, chain_id, genesis) = (s.pd_endpoints.clone(), s.chain_id, s.genesis.clone());
        let task = tokio::spawn(async move {
            let store = TikvStore::connect(pd).await?;
            let ledger = Ledger::new(
                store,
                Config {
                    chain_id,
                    ..Config::default()
                },
                system_clock(),
            );
            let created = ledger.ensure_genesis(&genesis).await?;
            Ok::<_, payment_api::error::RpcError>((ledger, created))
        });
        match task.await {
            Ok(Ok((ledger, created))) => {
                if created {
                    tracing::info!(cuentas = s.genesis.len(), "génesis creado");
                }
                return Ok(ledger);
            }
            Ok(Err(e)) => last = e.to_string(),
            Err(e) if e.is_panic() => {
                last = "tikv-client entró en pánico (TiKV todavía no está listo)".into()
            }
            Err(e) => last = e.to_string(),
        }
        tracing::warn!(
            "TiKV no está listo ({last}); intento {attempt}/{ATTEMPTS}, reintento en 2 s"
        );
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    Err(payment_api::error::RpcError::Storage(format!(
        "TiKV no estuvo listo en 2 minutos: {last}"
    )))
}

async fn run() -> payment_api::error::Result<()> {
    let s = Settings::from_env()?;
    tracing::info!(pd = ?s.pd_endpoints, "conectando a TiKV");
    let ledger = Arc::new(connect_and_bootstrap(&s).await?);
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

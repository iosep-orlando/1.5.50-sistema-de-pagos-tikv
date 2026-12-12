//! Configuración por variables de entorno (con valores por defecto para desarrollo).

use std::net::SocketAddr;

use crate::crypto::Address;
use crate::error::{Result, RpcError};
use crate::ledger::genesis;

pub struct Settings {
    pub rpc_addr: SocketAddr,
    pub pd_endpoints: Vec<String>,
    pub chain_id: u64,
    pub genesis: Vec<(Address, u128)>,
}

/// `genesis.json` va dentro del binario; `GENESIS_FILE` permite usar otro.
const DEFAULT_GENESIS: &str = include_str!("../genesis.json");

impl Settings {
    pub fn from_env() -> Result<Settings> {
        let get = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
        let rpc_addr = get("RPC_ADDR", "0.0.0.0:8545")
            .parse()
            .map_err(|_| RpcError::InvalidParams("RPC_ADDR inválida".into()))?;
        let pd_endpoints = get("PD_ENDPOINTS", "127.0.0.1:2379")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let chain_id = get("CHAIN_ID", "1337")
            .parse()
            .map_err(|_| RpcError::InvalidParams("CHAIN_ID inválido".into()))?;
        let genesis_json = match std::env::var("GENESIS_FILE") {
            Ok(path) => std::fs::read_to_string(&path)
                .map_err(|e| RpcError::InvalidParams(format!("{path}: {e}")))?,
            Err(_) => DEFAULT_GENESIS.to_string(),
        };
        Ok(Settings {
            rpc_addr,
            pd_endpoints,
            chain_id,
            genesis: genesis::parse(&genesis_json)?,
        })
    }
}

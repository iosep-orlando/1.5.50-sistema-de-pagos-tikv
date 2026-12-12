//! Errores de la API, con su código JSON-RPC.
//!
//! Los códigos -32700…-32603 son los del estándar JSON-RPC 2.0; los del rango
//! -32000…-32099 son "errores de servidor" propios de esta API.

use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum RpcError {
    #[error("JSON inválido: {0}")]
    Parse(String),
    #[error("petición inválida: {0}")]
    InvalidRequest(String),
    #[error("el método {0} no existe")]
    MethodNotFound(String),
    #[error("parámetros inválidos: {0}")]
    InvalidParams(String),
    #[error("firma inválida: {0}")]
    InvalidSignature(String),
    #[error("nonce incorrecto: se esperaba {expected}, llegó {got}")]
    BadNonce { expected: String, got: String },
    #[error("saldo insuficiente: hay {balance}, se quieren enviar {value}")]
    InsufficientFunds { balance: u128, value: u128 },
    #[error("la cuenta ya tiene una transacción esperando aprobación: {0}")]
    PendingExists(String),
    #[error("padre inválido en el TANGLE: {0}")]
    BadParent(String),
    #[error("no existe: {0}")]
    NotFound(String),
    #[error("la transacción no está pendiente (estado: {0})")]
    NotPending(String),
    #[error("no autorizado: {0}")]
    Unauthorized(String),
    #[error("transacción rechazada: {0}")]
    Rejected(String),
    #[error("conflicto de escritura en TiKV")]
    Conflict,
    #[error("almacenamiento no disponible: {0}")]
    Storage(String),
}

impl RpcError {
    pub fn code(&self) -> i64 {
        match self {
            RpcError::Parse(_) => -32700,
            RpcError::InvalidRequest(_) => -32600,
            RpcError::MethodNotFound(_) => -32601,
            RpcError::InvalidParams(_) => -32602,
            RpcError::InvalidSignature(_) => -32001,
            RpcError::BadNonce { .. } => -32002,
            RpcError::InsufficientFunds { .. } => -32003,
            RpcError::PendingExists(_) => -32004,
            RpcError::BadParent(_) => -32005,
            RpcError::NotFound(_) => -32006,
            RpcError::NotPending(_) => -32007,
            RpcError::Unauthorized(_) => -32008,
            RpcError::Rejected(_) => -32009,
            RpcError::Conflict | RpcError::Storage(_) => -32603,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "code": self.code(), "message": self.to_string() })
    }
}

pub type Result<T> = std::result::Result<T, RpcError>;

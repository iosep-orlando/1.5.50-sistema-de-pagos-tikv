//! JSON-RPC 2.0: peticiones sueltas o en lote, como un nodo Ethereum.

pub mod methods;
pub mod server;

use serde_json::{Value, json};

use crate::error::RpcError;

/// Respuesta de éxito o de error para un `id`.
pub fn response(id: Value, result: Result<Value, RpcError>) -> Value {
    match result {
        Ok(v) => json!({ "jsonrpc": "2.0", "id": id, "result": v }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e.to_json() }),
    }
}

/// Valida la forma de una petición. Devuelve (id, método, params).
pub fn parse_request(v: &Value) -> Result<(Value, String, Value), (Value, RpcError)> {
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    if v.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err((
            id,
            RpcError::InvalidRequest("falta \"jsonrpc\": \"2.0\"".into()),
        ));
    }
    let method = match v.get("method").and_then(Value::as_str) {
        Some(m) => m.to_string(),
        None => return Err((id, RpcError::InvalidRequest("falta \"method\"".into()))),
    };
    let params = v.get("params").cloned().unwrap_or(Value::Array(vec![]));
    if !params.is_array() && !params.is_object() {
        return Err((
            id,
            RpcError::InvalidRequest("\"params\" tiene que ser lista u objeto".into()),
        ));
    }
    Ok((id, method, params))
}

/// Parámetro `i` de una lista (o el objeto entero si vino como objeto y se pide el 0).
pub fn param(params: &Value, i: usize) -> Option<&Value> {
    match params {
        Value::Array(a) => a.get(i),
        Value::Object(_) if i == 0 => Some(params),
        _ => None,
    }
}

pub fn str_param<'a>(params: &'a Value, i: usize, name: &str) -> Result<&'a str, RpcError> {
    param(params, i)
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::InvalidParams(format!("falta {name} (posición {i})")))
}

pub fn field<'a>(obj: &'a Value, name: &str) -> Result<&'a str, RpcError> {
    obj.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::InvalidParams(format!("falta el campo {name}")))
}

#[cfg(test)]
mod tests;

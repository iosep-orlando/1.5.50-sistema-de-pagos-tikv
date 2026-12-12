//! Una cuenta: saldo, cadena de nonces y la transacción que espera aprobación.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::crypto::{Address, Hash, hex0x};
use crate::model::ZERO_HASH;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub address: Address,
    pub balance: u128,
    /// Hash de la última transacción confirmada enviada: el nonce que debe traer la próxima.
    pub nonce: Hash,
    /// Transacción enviada que espera la aprobación del móvil (como mucho una).
    pub pending: Option<Hash>,
    pub sent: u64,
    pub received: u64,
}

impl Account {
    pub fn new(address: Address) -> Self {
        Account {
            address,
            balance: 0,
            nonce: ZERO_HASH,
            pending: None,
            sent: 0,
            received: 0,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "address": hex0x(&self.address),
            "balance": self.balance.to_string(),
            "nonce": hex0x(&self.nonce),
            "pending": self.pending.map(|h| hex0x(&h)),
            "sent": self.sent,
            "received": self.received,
        })
    }
}

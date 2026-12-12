//! La transacción: formato RLP firmado, como en Ethereum, con dos padres del TANGLE.
//!
//! ```text
//! datos firmados = RLP([chainId, from, to, value, nonce, [padre1, padre2], timestamp])
//! hash de firma  = keccak256(datos firmados)
//! raw            = RLP([chainId, from, to, value, nonce, [padre1, padre2], timestamp, v, r, s])
//! hash           = keccak256(raw)
//! ```
//! `nonce` es el hash de la última transacción confirmada del emisor (32 ceros la primera vez).

use rlp::{Rlp, RlpStream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::crypto::{Address, Hash, hex0x, keccak256, recover_signer};
use crate::error::{Result, RpcError};

pub const ZERO_HASH: Hash = [0u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    Confirmed,
    Cancelled,
}

impl Status {
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Confirmed => "confirmed",
            Status::Cancelled => "cancelled",
        }
    }
}

/// Lo que firma el usuario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsigned {
    pub chain_id: u64,
    pub from: Address,
    pub to: Address,
    pub value: u128,
    pub nonce: Hash,
    pub parents: [Hash; 2],
    pub timestamp: u64,
}

impl Unsigned {
    fn append_fields(&self, s: &mut RlpStream) {
        s.append(&self.chain_id);
        s.append(&self.from.as_slice());
        s.append(&self.to.as_slice());
        s.append(&self.value);
        s.append(&self.nonce.as_slice());
        s.begin_list(2);
        s.append(&self.parents[0].as_slice());
        s.append(&self.parents[1].as_slice());
        s.append(&self.timestamp);
    }

    pub fn signing_hash(&self) -> Hash {
        let mut s = RlpStream::new_list(7);
        self.append_fields(&mut s);
        keccak256(&s.out())
    }

    /// RLP de la transacción firmada (lo que viaja en `eth_sendRawTransaction`).
    pub fn encode_signed(&self, sig: &[u8; 65]) -> Vec<u8> {
        let mut s = RlpStream::new_list(10);
        self.append_fields(&mut s);
        s.append(&sig[64]);
        s.append(&trim(&sig[..32]));
        s.append(&trim(&sig[32..64]));
        s.out().to_vec()
    }
}

/// r y s van en RLP como enteros: sin ceros a la izquierda.
fn trim(b: &[u8]) -> &[u8] {
    let start = b.iter().position(|&x| x != 0).unwrap_or(b.len());
    &b[start..]
}

fn fixed<const N: usize>(item: Rlp, what: &str) -> Result<[u8; N]> {
    let data = item
        .data()
        .map_err(|e| RpcError::InvalidParams(format!("{what}: {e}")))?;
    data.try_into()
        .map_err(|_| RpcError::InvalidParams(format!("{what}: se esperaban {N} bytes")))
}

fn left_pad32(b: &[u8], what: &str) -> Result<[u8; 32]> {
    if b.len() > 32 {
        return Err(RpcError::InvalidParams(format!("{what}: más de 32 bytes")));
    }
    let mut out = [0u8; 32];
    out[32 - b.len()..].copy_from_slice(b);
    Ok(out)
}

/// Transacción guardada en TiKV.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub hash: Hash,
    pub chain_id: u64,
    pub from: Address,
    pub to: Address,
    pub value: u128,
    pub nonce: Hash,
    pub parents: [Hash; 2],
    pub timestamp: u64,
    #[serde(with = "sig_serde")]
    pub signature: [u8; 65],
    pub status: Status,
    pub received_at: u64,
    pub settled_at: Option<u64>,
    /// Cuántas transacciones confirmadas la citan como padre (su "peso" en el TANGLE).
    pub approvals: u32,
    pub genesis: bool,
}

mod sig_serde {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[u8; 65], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 65], D::Error> {
        let s = String::deserialize(d)?;
        let v = hex::decode(s).map_err(serde::de::Error::custom)?;
        v.try_into()
            .map_err(|_| serde::de::Error::custom("firma de largo inválido"))
    }
}

impl Transaction {
    /// Decodifica y verifica: el firmante recuperado de la firma tiene que ser `from`.
    pub fn decode_and_verify(raw: &[u8], now: u64) -> Result<Transaction> {
        let rlp = Rlp::new(raw);
        if !rlp.is_list() || rlp.item_count().ok() != Some(10) {
            return Err(RpcError::InvalidParams(
                "la transacción no es una lista RLP de 10 campos".into(),
            ));
        }
        let field = |i: usize| {
            rlp.at(i)
                .map_err(|e| RpcError::InvalidParams(format!("campo {i}: {e}")))
        };
        let parents_rlp = field(5)?;
        if parents_rlp.item_count().ok() != Some(2) {
            return Err(RpcError::InvalidParams(
                "tiene que citar exactamente 2 padres".into(),
            ));
        }
        let num = |i: usize, what: &str| -> Result<u128> {
            field(i)?
                .as_val::<u128>()
                .map_err(|e| RpcError::InvalidParams(format!("{what}: {e}")))
        };
        let unsigned = Unsigned {
            chain_id: num(0, "chainId")? as u64,
            from: fixed(field(1)?, "from")?,
            to: fixed(field(2)?, "to")?,
            value: num(3, "value")?,
            nonce: fixed(field(4)?, "nonce")?,
            parents: [
                fixed(
                    parents_rlp
                        .at(0)
                        .map_err(|e| RpcError::InvalidParams(e.to_string()))?,
                    "padre 1",
                )?,
                fixed(
                    parents_rlp
                        .at(1)
                        .map_err(|e| RpcError::InvalidParams(e.to_string()))?,
                    "padre 2",
                )?,
            ],
            timestamp: num(6, "timestamp")? as u64,
        };
        let v: u8 = field(7)?
            .as_val()
            .map_err(|e| RpcError::InvalidParams(format!("v: {e}")))?;
        let r = left_pad32(
            field(8)?
                .data()
                .map_err(|e| RpcError::InvalidParams(format!("r: {e}")))?,
            "r",
        )?;
        let s = left_pad32(
            field(9)?
                .data()
                .map_err(|e| RpcError::InvalidParams(format!("s: {e}")))?,
            "s",
        )?;
        let mut signature = [0u8; 65];
        signature[..32].copy_from_slice(&r);
        signature[32..64].copy_from_slice(&s);
        signature[64] = v;

        let signer = recover_signer(&unsigned.signing_hash(), &signature)?;
        if signer != unsigned.from {
            return Err(RpcError::InvalidSignature(format!(
                "la firmó {} pero dice venir de {}",
                hex0x(&signer),
                hex0x(&unsigned.from)
            )));
        }
        Ok(Transaction {
            hash: keccak256(raw),
            chain_id: unsigned.chain_id,
            from: unsigned.from,
            to: unsigned.to,
            value: unsigned.value,
            nonce: unsigned.nonce,
            parents: unsigned.parents,
            timestamp: unsigned.timestamp,
            signature,
            status: Status::Pending,
            received_at: now,
            settled_at: None,
            approvals: 0,
            genesis: false,
        })
    }

    /// Vista JSON para la API (campos en hex, montos en decimal para no perder precisión en JS).
    pub fn to_json(&self) -> Value {
        json!({
            "hash": hex0x(&self.hash),
            "chainId": format!("0x{:x}", self.chain_id),
            "from": hex0x(&self.from),
            "to": hex0x(&self.to),
            "value": self.value.to_string(),
            "nonce": hex0x(&self.nonce),
            "parents": self.parents.iter().map(|p| hex0x(p)).collect::<Vec<_>>(),
            "timestamp": self.timestamp,
            "status": self.status.as_str(),
            "receivedAt": self.received_at,
            "settledAt": self.settled_at,
            "approvals": self.approvals,
            "genesis": self.genesis,
        })
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use crate::crypto::testing::{address, sign};
    use k256::ecdsa::SigningKey;

    pub fn signed(
        key: &SigningKey,
        to: Address,
        value: u128,
        nonce: Hash,
        parents: [Hash; 2],
        ts: u64,
    ) -> Vec<u8> {
        let u = Unsigned {
            chain_id: 1337,
            from: address(key),
            to,
            value,
            nonce,
            parents,
            timestamp: ts,
        };
        let sig: [u8; 65] = sign(key, &u.signing_hash()).try_into().unwrap();
        u.encode_signed(&sig)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::signed;
    use super::*;
    use crate::crypto::testing::{address, key};

    #[test]
    fn ida_y_vuelta_con_firma_valida() {
        let k = key(3);
        let raw = signed(
            &k,
            [9; 20],
            250,
            ZERO_HASH,
            [[1; 32], [2; 32]],
            1_700_000_000_000,
        );
        let tx = Transaction::decode_and_verify(&raw, 5).unwrap();
        assert_eq!(tx.from, address(&k));
        assert_eq!(tx.to, [9; 20]);
        assert_eq!(tx.value, 250);
        assert_eq!(tx.parents, [[1; 32], [2; 32]]);
        assert_eq!(tx.status, Status::Pending);
        assert_eq!(tx.received_at, 5);
        assert_eq!(tx.hash, keccak256(&raw));
        assert_eq!(tx.to_json()["value"], "250");
    }

    /// Mismo vector que seed/src/sdk.test.ts: viem (TypeScript) y k256 (Rust) firman con
    /// RFC 6979, así que la misma transacción tiene que dar exactamente los mismos bytes.
    pub const VIEM_RAW: &str = "f8de820539941a642f0e3c3af545e7acbd38b07251b3990914f194090909090909090909090909090909090909090981faa00000000000000000000000000000000000000000000000000000000000000000f842a00101010101010101010101010101010101010101010101010101010101010101a0020202020202020202020202020202020202020202020202020202020202020286018bcfe568001ca0fcaea36e014e497b7a6ac7971474b1bb064ecf20b87b5a5218f6faff2c11ee0aa0738efc7c484ca6de5f250e62c285f7dbdb68a7679043233f103ae59a69b256d7";

    #[test]
    fn vector_cruzado_con_viem() {
        let raw = signed(
            &key(1),
            [9; 20],
            250,
            ZERO_HASH,
            [[1; 32], [2; 32]],
            1_700_000_000_000,
        );
        assert_eq!(
            hex::encode(&raw),
            VIEM_RAW,
            "Rust y viem codifican/firman distinto"
        );
        let tx = Transaction::decode_and_verify(&hex::decode(VIEM_RAW).unwrap(), 0).unwrap();
        assert_eq!(
            hex::encode(tx.from),
            "1a642f0e3c3af545e7acbd38b07251b3990914f1"
        );
        assert_eq!(
            hex::encode(tx.hash),
            "f8390511ca7c9af6642b0c532f94360c2eeac4a09643a056d8cb0f82eaf3ffb2"
        );
    }

    #[test]
    fn from_falso_se_rechaza() {
        // Firma la clave 3 pero el campo from dice otra dirección.
        let k = key(3);
        let u = Unsigned {
            chain_id: 1337,
            from: [7; 20],
            to: [9; 20],
            value: 1,
            nonce: ZERO_HASH,
            parents: [[1; 32]; 2],
            timestamp: 1,
        };
        let sig: [u8; 65] = crate::crypto::testing::sign(&k, &u.signing_hash())
            .try_into()
            .unwrap();
        let err = Transaction::decode_and_verify(&u.encode_signed(&sig), 0).unwrap_err();
        assert!(matches!(err, RpcError::InvalidSignature(_)), "{err}");
    }

    #[test]
    fn cualquier_campo_alterado_invalida_la_firma() {
        let k = key(4);
        let raw = signed(&k, [9; 20], 100, ZERO_HASH, [[1; 32], [2; 32]], 1);
        // Cambiar un byte del monto o del destino cambia el hash de firma → otro firmante.
        let mut tampered = raw.clone();
        let pos = raw.windows(20).position(|w| w == [9; 20]).unwrap();
        tampered[pos] = 8;
        assert!(Transaction::decode_and_verify(&tampered, 0).is_err());
    }

    #[test]
    fn formatos_rotos() {
        assert!(
            Transaction::decode_and_verify(&[0xc0], 0).is_err(),
            "lista vacía"
        );
        assert!(
            Transaction::decode_and_verify(b"\x83abc", 0).is_err(),
            "no es lista"
        );
        let mut s = RlpStream::new_list(10);
        for _ in 0..5 {
            s.append(&1u8);
        }
        s.begin_list(1).append(&[1u8; 32].as_slice());
        for _ in 0..4 {
            s.append(&1u8);
        }
        assert!(
            Transaction::decode_and_verify(&s.out(), 0).is_err(),
            "un solo padre"
        );
    }

    #[test]
    fn guardado_en_json_y_de_vuelta() {
        let tx = Transaction::decode_and_verify(
            &signed(&key(5), [1; 20], 1, ZERO_HASH, [[3; 32]; 2], 1),
            0,
        )
        .unwrap();
        let back: Transaction = serde_json::from_slice(&serde_json::to_vec(&tx).unwrap()).unwrap();
        assert_eq!(back, tx);
    }
}

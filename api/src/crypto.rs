//! Criptografía estilo Ethereum: keccak256, direcciones y firmas secp256k1.
//!
//! - Dirección = últimos 20 bytes de keccak256(clave pública sin comprimir, sin el 0x04).
//! - Firma = r (32) ‖ s (32) ‖ v (1), con v = 27 o 28 como en Ethereum.
//! - El servidor no confía en ningún campo `from`: recupera la clave pública de la firma.

use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
use sha3::{Digest, Keccak256};

use crate::error::RpcError;

pub type Hash = [u8; 32];
pub type Address = [u8; 20];

pub fn keccak256(data: &[u8]) -> Hash {
    Keccak256::digest(data).into()
}

/// Dirección Ethereum de una clave pública.
pub fn address_of(key: &VerifyingKey) -> Address {
    let point = key.to_encoded_point(false);
    let hash = keccak256(&point.as_bytes()[1..]);
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&hash[12..]);
    addr
}

/// Quién firmó `hash`. Acepta v = 27/28 (Ethereum) o 0/1.
pub fn recover_signer(hash: &Hash, sig: &[u8]) -> Result<Address, RpcError> {
    if sig.len() != 65 {
        return Err(RpcError::InvalidSignature(format!(
            "la firma mide {} bytes, se esperaban 65",
            sig.len()
        )));
    }
    let v = match sig[64] {
        27 | 28 => sig[64] - 27,
        0 | 1 => sig[64],
        other => {
            return Err(RpcError::InvalidSignature(format!(
                "v = {other} no es válido"
            )));
        }
    };
    let signature = Signature::from_slice(&sig[..64])
        .map_err(|_| RpcError::InvalidSignature("r o s fuera de rango".into()))?;
    // Ethereum exige s en la mitad baja de la curva (EIP-2): si no, hay dos firmas válidas por mensaje.
    if signature.normalize_s().is_some() {
        return Err(RpcError::InvalidSignature(
            "s alto (EIP-2): firma maleable".into(),
        ));
    }
    let recid = RecoveryId::from_byte(v)
        .ok_or_else(|| RpcError::InvalidSignature("recovery id inválido".into()))?;
    let key = VerifyingKey::recover_from_prehash(hash, &signature, recid)
        .map_err(|_| RpcError::InvalidSignature("no se pudo recuperar la clave pública".into()))?;
    Ok(address_of(&key))
}

/// Hash de un mensaje firmado con `personal_sign` (EIP-191), el "firmar mensaje" de las billeteras.
pub fn eip191_hash(message: &str) -> Hash {
    let mut data = format!("\x19Ethereum Signed Message:\n{}", message.len()).into_bytes();
    data.extend_from_slice(message.as_bytes());
    keccak256(&data)
}

pub fn hex0x(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}

/// `0x`-hex de largo fijo (direcciones, hashes).
pub fn parse_fixed<const N: usize>(s: &str, what: &str) -> Result<[u8; N], RpcError> {
    let raw = parse_hex(s, what)?;
    raw.try_into().map_err(|v: Vec<u8>| {
        RpcError::InvalidParams(format!(
            "{what}: se esperaban {N} bytes, llegaron {}",
            v.len()
        ))
    })
}

pub fn parse_hex(s: &str, what: &str) -> Result<Vec<u8>, RpcError> {
    let body = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .ok_or_else(|| RpcError::InvalidParams(format!("{what}: falta el prefijo 0x")))?;
    hex::decode(body)
        .map_err(|_| RpcError::InvalidParams(format!("{what}: no es hexadecimal válido")))
}

#[cfg(test)]
pub mod testing {
    //! Firmar en los tests como lo hace la web (viem).
    use super::*;
    use k256::ecdsa::SigningKey;

    pub fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed.max(1); 32].into()).unwrap()
    }

    pub fn address(key: &SigningKey) -> Address {
        address_of(key.verifying_key())
    }

    pub fn sign(key: &SigningKey, hash: &Hash) -> Vec<u8> {
        let (sig, recid) = key.sign_prehash_recoverable(hash).unwrap();
        let mut out = sig.to_bytes().to_vec();
        out.push(recid.to_byte() + 27);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn keccak_de_la_cadena_vacia() {
        // Vector conocido: keccak256("") de Ethereum (no es SHA3-256 del NIST).
        assert_eq!(
            hex::encode(keccak256(b"")),
            "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
        );
    }

    #[test]
    fn direccion_de_la_clave_privada_1() {
        // Clave privada 0x00…01 → 0x7e5f4552091a69125d5dfcb7b8c2659029395bdf (vector público).
        let mut sk = [0u8; 32];
        sk[31] = 1;
        let key = k256::ecdsa::SigningKey::from_bytes(&sk.into()).unwrap();
        assert_eq!(
            hex::encode(address_of(key.verifying_key())),
            "7e5f4552091a69125d5dfcb7b8c2659029395bdf"
        );
    }

    #[test]
    fn recupera_el_firmante_y_detecta_firmas_rotas() {
        let k = key(7);
        let h = keccak256(b"pago");
        let sig = sign(&k, &h);
        assert_eq!(recover_signer(&h, &sig).unwrap(), address(&k));
        // Otro mensaje con la misma firma → otra dirección (no la del firmante).
        assert_ne!(
            recover_signer(&keccak256(b"otro"), &sig).unwrap(),
            address(&k)
        );
        let mut v01 = sig.clone();
        v01[64] -= 27;
        assert_eq!(
            recover_signer(&h, &v01).unwrap(),
            address(&k),
            "v = 0/1 también vale"
        );
        assert!(recover_signer(&h, &sig[..64]).is_err());
        let mut bad_v = sig.clone();
        bad_v[64] = 5;
        assert!(recover_signer(&h, &bad_v).is_err());
    }

    #[test]
    fn rechaza_s_alto_eip2() {
        let k = key(9);
        let h = keccak256(b"x");
        let sig = sign(&k, &h);
        // s' = n - s: la firma "gemela" que EIP-2 prohíbe.
        let s = Signature::from_slice(&sig[..64]).unwrap();
        let (r, s_low) = (s.r(), s.s());
        let high = Signature::from_scalars(r, -*s_low).unwrap();
        let mut twin = high.to_bytes().to_vec();
        twin.push(55 - sig[64]); // 27 ↔ 28
        let err = recover_signer(&h, &twin).unwrap_err();
        assert!(err.to_string().contains("EIP-2"), "{err}");
    }

    #[test]
    fn eip191_coincide_con_personal_sign() {
        // keccak256("\x19Ethereum Signed Message:\n5hello"), calculado con ethers/viem.
        assert_eq!(
            hex::encode(eip191_hash("hello")),
            "50b2c43fd39106bafbba0da34fc430e1f91e3c96ea2acee2bc34119f92b37750"
        );
    }

    #[test]
    fn hex_estricto() {
        assert_eq!(parse_fixed::<2>("0xabcd", "x").unwrap(), [0xab, 0xcd]);
        assert!(parse_fixed::<2>("abcd", "x").is_err());
        assert!(parse_fixed::<2>("0xabc", "x").is_err());
        assert!(parse_fixed::<3>("0xabcd", "x").is_err());
        assert_eq!(hex0x(&[1, 2]), "0x0102");
    }
}

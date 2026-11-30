use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rand::RngCore;
use zeroize::Zeroizing;

use crate::error::{CryptoError, Result};

pub const AEAD_VERSION_V1: u8 = 0x01;
const NONCE_LEN: usize = 12;

pub fn encrypt_aead(key: &[u8; 32], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::EncryptionFailed)?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::EncryptionFailed)?;

    let mut out = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
    out.push(AEAD_VERSION_V1);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_aead(key: &[u8; 32], blob: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if blob.len() < 1 + NONCE_LEN + 16 {
        return Err(CryptoError::InvalidFormat("ciphertext too short".into()));
    }
    if blob[0] != AEAD_VERSION_V1 {
        return Err(CryptoError::InvalidFormat(format!(
            "unsupported AEAD version: {}",
            blob[0]
        )));
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::DecryptionFailed)?;
    let nonce = Nonce::from_slice(&blob[1..1 + NONCE_LEN]);
    let ciphertext = &blob[1 + NONCE_LEN..];

    cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CryptoError::DecryptionFailed)
}

pub fn encrypt_aead_b64(key: &[u8; 32], plaintext: &[u8], aad: &[u8]) -> Result<String> {
    let bytes = encrypt_aead(key, plaintext, aad)?;
    Ok(B64.encode(bytes))
}

pub fn decrypt_aead_b64(key: &[u8; 32], encoded: &str, aad: &[u8]) -> Result<Vec<u8>> {
    let bytes = B64.decode(encoded)?;
    decrypt_aead(key, &bytes, aad)
}

pub fn wrap_vault_key_kek(
    kek: &[u8; 32],
    vault_key: &[u8; 32],
    epoch: u32,
) -> Result<String> {
    let aad = format!("vault_wrap:kek:v1:{epoch}");
    encrypt_aead_b64(kek, vault_key, aad.as_bytes())
}

pub fn unwrap_vault_key_kek(
    kek: &[u8; 32],
    wrapped_b64: &str,
    epoch: u32,
) -> Result<Zeroizing<[u8; 32]>> {
    let aad = format!("vault_wrap:kek:v1:{epoch}");
    let raw = decrypt_aead_b64(kek, wrapped_b64, aad.as_bytes())?;
    let arr: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| CryptoError::InvalidFormat("wrapped key length != 32".into()))?;
    Ok(Zeroizing::new(arr))
}

pub fn wrap_vault_key_recovery(
    recovery_wrap_key: &[u8; 32],
    vault_key: &[u8; 32],
    epoch: u32,
) -> Result<String> {
    let aad = format!("vault_wrap:recovery:v1:{epoch}");
    encrypt_aead_b64(recovery_wrap_key, vault_key, aad.as_bytes())
}

pub fn unwrap_vault_key_recovery(
    recovery_wrap_key: &[u8; 32],
    wrapped_b64: &str,
    epoch: u32,
) -> Result<Zeroizing<[u8; 32]>> {
    let aad = format!("vault_wrap:recovery:v1:{epoch}");
    let raw = decrypt_aead_b64(recovery_wrap_key, wrapped_b64, aad.as_bytes())?;
    let arr: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| CryptoError::InvalidFormat("wrapped key length != 32".into()))?;
    Ok(Zeroizing::new(arr))
}

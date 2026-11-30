use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{CryptoError, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost: 65_536,
            t_cost: 3,
            p_cost: 4,
        }
    }
}

impl KdfParams {
    pub fn fast_for_tests() -> Self {
        Self {
            m_cost: 1024,
            t_cost: 1,
            p_cost: 1,
        }
    }
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct MasterSubkeys {
    pub kek: [u8; 32],
    pub auth_key: [u8; 32],
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct VaultSubkeys {
    pub data_key: [u8; 32],
    pub index_key: [u8; 32],
    pub local_key: [u8; 32],
}

pub fn generate_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    salt
}

pub fn generate_vault_key() -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0u8; 32]);
    rand::rngs::OsRng.fill_bytes(&mut *key);
    key
}

pub fn derive_master_subkeys(
    password: &str,
    salt: &[u8],
    params: &KdfParams,
) -> Result<MasterSubkeys> {
    if salt.len() < 8 {
        return Err(CryptoError::KdfFailed("salt too short".into()));
    }
    let argon_params = Params::new(params.m_cost, params.t_cost, params.p_cost, Some(32))
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);

    let mut master_secret = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut *master_secret)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;

    let hk = Hkdf::<Sha256>::new(None, &*master_secret);
    let mut kek = [0u8; 32];
    let mut auth_key = [0u8; 32];
    hk.expand(b"envo:v1:kek", &mut kek)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
    hk.expand(b"envo:v1:auth", &mut auth_key)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;

    Ok(MasterSubkeys { kek, auth_key })
}

pub fn derive_vault_subkeys(vault_key: &[u8; 32]) -> Result<VaultSubkeys> {
    let hk = Hkdf::<Sha256>::new(None, vault_key);
    let mut data_key = [0u8; 32];
    let mut index_key = [0u8; 32];
    let mut local_key = [0u8; 32];

    hk.expand(b"envo:v1:data", &mut data_key)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
    hk.expand(b"envo:v1:blind-index", &mut index_key)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
    hk.expand(b"envo:v1:local-cache", &mut local_key)
        .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;

    Ok(VaultSubkeys {
        data_key,
        index_key,
        local_key,
    })
}

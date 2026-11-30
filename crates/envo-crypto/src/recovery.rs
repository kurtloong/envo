use data_encoding::BASE32_NOPAD;
use hkdf::Hkdf;
use rand::RngCore;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{CryptoError, Result};

const RECOVERY_PREFIX: &str = "ENVO";

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct RecoveryKey {
    secret: [u8; 32],
}

impl RecoveryKey {
    pub fn generate() -> Self {
        let mut secret = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut secret);
        Self { secret }
    }

    pub fn from_bytes(secret: [u8; 32]) -> Self {
        Self { secret }
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.secret
    }

    pub fn format_display(&self) -> Zeroizing<String> {
        let checksum = compute_checksum(&self.secret);
        let mut payload = Zeroizing::new([0u8; 34]);
        payload[..32].copy_from_slice(&self.secret);
        payload[32..34].copy_from_slice(&checksum);

        let encoded = BASE32_NOPAD.encode(&*payload);
        let mut out = String::from(RECOVERY_PREFIX);
        for chunk in encoded.as_bytes().chunks(4) {
            out.push('-');
            out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        }
        Zeroizing::new(out)
    }

    pub fn parse(input: &str) -> Result<Self> {
        let cleaned: String = input
            .trim()
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect::<String>()
            .to_ascii_uppercase();

        let body = cleaned
            .strip_prefix(RECOVERY_PREFIX)
            .ok_or_else(|| CryptoError::InvalidRecoveryKey("missing ENVO prefix".into()))?;

        let decoded = Zeroizing::new(
            BASE32_NOPAD
                .decode(body.as_bytes())
                .map_err(|e| CryptoError::InvalidRecoveryKey(e.to_string()))?,
        );

        if decoded.len() != 34 {
            return Err(CryptoError::InvalidRecoveryKey(format!(
                "unexpected length {}",
                decoded.len()
            )));
        }

        let mut secret = [0u8; 32];
        secret.copy_from_slice(&decoded[..32]);
        let expected = compute_checksum(&secret);
        if decoded[32..34] != expected {
            secret.zeroize();
            return Err(CryptoError::InvalidRecoveryKey("checksum mismatch".into()));
        }

        Ok(Self { secret })
    }

    pub fn derive_wrap_key(&self) -> Result<Zeroizing<[u8; 32]>> {
        let hk = Hkdf::<Sha256>::new(None, &self.secret);
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(b"envo:v1:recovery-wrap", &mut *out)
            .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
        Ok(out)
    }

    pub fn derive_auth_key(&self) -> Result<Zeroizing<[u8; 32]>> {
        let hk = Hkdf::<Sha256>::new(None, &self.secret);
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(b"envo:v1:recovery-auth", &mut *out)
            .map_err(|e| CryptoError::KdfFailed(e.to_string()))?;
        Ok(out)
    }
}

fn compute_checksum(secret: &[u8; 32]) -> [u8; 2] {
    let mut hasher = Sha256::new();
    hasher.update(b"envo:v1:recovery-checksum:");
    hasher.update(secret);
    let digest = hasher.finalize();
    [digest[0], digest[1]]
}

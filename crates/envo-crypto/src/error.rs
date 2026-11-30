use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("key derivation failed: {0}")]
    KdfFailed(String),

    #[error("encryption failed")]
    EncryptionFailed,

    #[error("decryption failed or authentication tag mismatch")]
    DecryptionFailed,

    #[error("invalid ciphertext format: {0}")]
    InvalidFormat(String),

    #[error("invalid recovery key: {0}")]
    InvalidRecoveryKey(String),

    #[error("invalid base64 encoding: {0}")]
    InvalidBase64(#[from] base64::DecodeError),
}

pub type Result<T> = std::result::Result<T, CryptoError>;

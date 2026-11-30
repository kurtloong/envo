use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("vault is not initialized or configured")]
    NotConfigured,

    #[error("vault is locked; unlock with master password")]
    Locked,

    #[error("this device has been revoked on the server")]
    DeviceRevoked,

    #[error("revision conflict on item {item_id}: server rev is {current_rev}")]
    Conflict { item_id: String, current_rev: i64 },

    #[error("server error ({status}) [{code}]: {message}")]
    Server {
        status: u16,
        code: String,
        message: String,
    },

    #[error("crypto error: {0}")]
    Crypto(#[from] envo_crypto::CryptoError),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Other(#[from] anyhow::Error),
}

pub type Result<T> = std::result::Result<T, SyncError>;

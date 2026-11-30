use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub fn blind_index(index_key: &[u8; 32], domain: &str, value: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(index_key).expect("HMAC key length is always valid");
    mac.update(domain.as_bytes());
    mac.update(b":");
    mac.update(value.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn content_mac(index_key: &[u8; 32], content: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(index_key).expect("HMAC key length is always valid");
    mac.update(b"content:");
    mac.update(content);
    hex::encode(mac.finalize().into_bytes())
}

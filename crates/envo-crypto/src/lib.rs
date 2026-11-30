pub mod aead;
pub mod blind_index;
pub mod error;
pub mod kdf;
pub mod recovery;

pub use aead::{
    decrypt_aead, decrypt_aead_b64, encrypt_aead, encrypt_aead_b64, unwrap_vault_key_kek,
    unwrap_vault_key_recovery, wrap_vault_key_kek, wrap_vault_key_recovery, AEAD_VERSION_V1,
};
pub use blind_index::{blind_index, content_mac};
pub use error::{CryptoError, Result};
pub use kdf::{
    derive_master_subkeys, derive_vault_subkeys, generate_salt, generate_vault_key, KdfParams,
    MasterSubkeys, VaultSubkeys,
};
pub use recovery::RecoveryKey;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aead_round_trip_and_tamper_detection() {
        let vault_key = generate_vault_key();
        let subkeys = derive_vault_subkeys(&vault_key).unwrap();
        let aad = b"v1|item|proj-1|item-1|1|1";
        let plaintext = b"DATABASE_URL=postgres://user:pass@localhost/db";

        let ciphertext = encrypt_aead(&subkeys.data_key, plaintext, aad).unwrap();
        assert_ne!(&ciphertext, plaintext);
        assert_eq!(ciphertext[0], AEAD_VERSION_V1);

        let decrypted = decrypt_aead(&subkeys.data_key, &ciphertext, aad).unwrap();
        assert_eq!(decrypted, plaintext);

        // Wrong AAD must fail
        assert!(decrypt_aead(&subkeys.data_key, &ciphertext, b"v1|item|proj-2|item-1|1|1").is_err());

        // Bit flip in ciphertext must fail
        let mut tampered = ciphertext.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(decrypt_aead(&subkeys.data_key, &tampered, aad).is_err());
    }

    #[test]
    fn master_key_envelope_password_change_and_recovery() {
        let params = KdfParams::fast_for_tests();
        let salt1 = generate_salt();
        let subkeys1 = derive_master_subkeys("StrongPass!123", &salt1, &params).unwrap();
        let vault_key = generate_vault_key();

        let wrapped_kek = wrap_vault_key_kek(&subkeys1.kek, &vault_key, 1).unwrap();
        let unwrapped = unwrap_vault_key_kek(&subkeys1.kek, &wrapped_kek, 1).unwrap();
        assert_eq!(*unwrapped, *vault_key);

        // Wrong password fails to unwrap
        let wrong = derive_master_subkeys("WrongPass", &salt1, &params).unwrap();
        assert!(unwrap_vault_key_kek(&wrong.kek, &wrapped_kek, 1).is_err());

        // Recovery key wrap & checksum check
        let rk = RecoveryKey::generate();
        let rk_str = rk.format_display();
        assert!(rk_str.starts_with("ENVO-"));
        let parsed = RecoveryKey::parse(&rk_str).unwrap();
        assert_eq!(parsed.as_bytes(), rk.as_bytes());

        // Corrupted recovery key rejected
        let mut bad_rk = rk_str.to_string();
        bad_rk.pop();
        bad_rk.push(if rk_str.ends_with('A') { 'B' } else { 'A' });
        assert!(RecoveryKey::parse(&bad_rk).is_err());

        let wrap_rk = parsed.derive_wrap_key().unwrap();
        let wrapped_recovery = wrap_vault_key_recovery(&wrap_rk, &vault_key, 1).unwrap();
        let recovered_vk = unwrap_vault_key_recovery(&wrap_rk, &wrapped_recovery, 1).unwrap();
        assert_eq!(*recovered_vk, *vault_key);

        // Password change re-wraps same VaultKey, existing encrypted data stays readable
        let vault_subs = derive_vault_subkeys(&vault_key).unwrap();
        let secret_blob = encrypt_aead(&vault_subs.data_key, b"API_KEY=xyz", b"aad").unwrap();

        let salt2 = generate_salt();
        let subkeys2 = derive_master_subkeys("NewStrongPass!456", &salt2, &params).unwrap();
        let rewrapped = wrap_vault_key_kek(&subkeys2.kek, &recovered_vk, 1).unwrap();
        let vk_after_pw_change = unwrap_vault_key_kek(&subkeys2.kek, &rewrapped, 1).unwrap();
        let subs_after = derive_vault_subkeys(&vk_after_pw_change).unwrap();
        assert_eq!(
            decrypt_aead(&subs_after.data_key, &secret_blob, b"aad").unwrap(),
            b"API_KEY=xyz"
        );
    }

    #[test]
    fn blind_index_deterministic_and_domain_separated() {
        let vk = generate_vault_key();
        let subs = derive_vault_subkeys(&vk).unwrap();
        let idx1 = blind_index(&subs.index_key, "remote", "github.com/kurt/envo");
        let idx2 = blind_index(&subs.index_key, "remote", "github.com/kurt/envo");
        let idx_other_domain = blind_index(&subs.index_key, "path", "github.com/kurt/envo");
        assert_eq!(idx1, idx2);
        assert_ne!(idx1, idx_other_domain);
    }
}

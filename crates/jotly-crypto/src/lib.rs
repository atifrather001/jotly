//! Cryptography: key management, per-note and library encryption.
//!
//! - **Key derivation**: Argon2id (passphrase → 32-byte key).
//! - **Encryption**: XChaCha20-Poly1305 AEAD (24-byte nonce, 16-byte tag).
//! - **Key storage**: OS keychain (macOS Keychain / Windows Credential Manager).
//!
//! Notes are encrypted individually with the session key; the plaintext body is
//! never written to disk when a note is marked encrypted.

use argon2::{Argon2, PasswordHasher};
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use keyring::Entry;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroize;

const KEYCHAIN_SERVICE: &str = "com.nexasecureai.jotly";
const MASTER_KEY_KEY: &str = "jotly_master_key";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;

/// A versioned, self-describing encrypted payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EncryptedPayload {
    pub nonce: String,
    pub ciphertext: String,
    pub algorithm: String,
    pub version: u32,
}

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("keychain error: {0}")]
    Keychain(String),
    #[error("derivation error: {0}")]
    Derivation(String),
    #[error("encoding error: {0}")]
    Encoding(String),
    #[error("encrypt error: {0}")]
    Encrypt(String),
    #[error("decrypt error: {0}")]
    Decrypt(String),
    #[error("utf8 error: {0}")]
    Utf8(String),
    #[error("locked: unlock the library first")]
    Locked,
}

/// A 32-byte symmetric key. Zeroized on drop.
pub struct SessionKey([u8; KEY_LEN]);

impl SessionKey {
    pub fn new(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for SessionKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Clone for SessionKey {
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

/// Derive a 32-byte master key from a passphrase using Argon2id.
pub fn derive_master_key(passphrase: &str, salt: &[u8]) -> Result<SessionKey, CryptoError> {
    let argon2 = Argon2::default();
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|e| CryptoError::Derivation(e.to_string()))?;
    Ok(SessionKey(out))
}

/// Generate a random salt.
pub fn generate_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

/// Encrypt plaintext with XChaCha20-Poly1305 using `key`.
pub fn encrypt(key: &[u8], plaintext: &[u8]) -> Result<EncryptedPayload, CryptoError> {
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    Ok(EncryptedPayload {
        nonce: STANDARD.encode(nonce_bytes),
        ciphertext: STANDARD.encode(ciphertext),
        algorithm: "XChaCha20-Poly1305".into(),
        version: 1,
    })
}

/// Decrypt an [`EncryptedPayload`] with `key`.
pub fn decrypt(key: &[u8], payload: &EncryptedPayload) -> Result<Vec<u8>, CryptoError> {
    if payload.version != 1 || payload.algorithm != "XChaCha20-Poly1305" {
        return Err(CryptoError::Decrypt("unsupported payload format".into()));
    }
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let nonce_bytes = STANDARD
        .decode(&payload.nonce)
        .map_err(|e| CryptoError::Encoding(e.to_string()))?;
    if nonce_bytes.len() != NONCE_LEN {
        return Err(CryptoError::Decrypt("bad nonce length".into()));
    }
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = STANDARD
        .decode(&payload.ciphertext)
        .map_err(|e| CryptoError::Encoding(e.to_string()))?;
    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    Ok(plaintext)
}

/// Serialize an [`EncryptedPayload`] to JSON bytes (what gets stored in the DB).
pub fn payload_to_bytes(p: &EncryptedPayload) -> Result<Vec<u8>, CryptoError> {
    serde_json::to_vec(p).map_err(|e| CryptoError::Encoding(e.to_string()))
}

/// Parse stored JSON bytes back into an [`EncryptedPayload`].
pub fn payload_from_bytes(bytes: &[u8]) -> Result<EncryptedPayload, CryptoError> {
    serde_json::from_slice(bytes).map_err(|e| CryptoError::Encoding(e.to_string()))
}

/// Encrypt a UTF-8 note body.
pub fn encrypt_note(key: &[u8], plaintext: &str) -> Result<EncryptedPayload, CryptoError> {
    encrypt(key, plaintext.as_bytes())
}

/// Decrypt a UTF-8 note body.
pub fn decrypt_note(key: &[u8], payload: &EncryptedPayload) -> Result<String, CryptoError> {
    let bytes = decrypt(key, payload)?;
    String::from_utf8(bytes).map_err(|e| CryptoError::Utf8(e.to_string()))
}

/// Hash a passphrase for storage (PHC string) using Argon2id.
pub fn hash_password(password: &str) -> Result<String, CryptoError> {
    use argon2::password_hash::SaltString;
    let mut salt_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt_bytes);
    let salt =
        SaltString::encode_b64(&salt_bytes).map_err(|e| CryptoError::Derivation(e.to_string()))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| CryptoError::Derivation(e.to_string()))
}

/// Verify a passphrase against a stored PHC string.
pub fn verify_password(password: &str, phc: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// OS keychain wrapper for the master key.
pub struct Keychain;

impl Keychain {
    fn entry() -> Result<Entry, CryptoError> {
        Entry::new(KEYCHAIN_SERVICE, MASTER_KEY_KEY)
            .map_err(|e| CryptoError::Keychain(e.to_string()))
    }
    pub fn store_master_key(key: &[u8]) -> Result<(), CryptoError> {
        let e = Self::entry()?;
        let encoded = STANDARD.encode(key);
        e.set_password(&encoded)
            .map_err(|e| CryptoError::Keychain(e.to_string()))
    }
    pub fn load_master_key() -> Result<Option<Vec<u8>>, CryptoError> {
        let e = Self::entry()?;
        match e.get_password() {
            Ok(pw) => Ok(Some(
                STANDARD
                    .decode(pw)
                    .map_err(|e| CryptoError::Encoding(e.to_string()))?,
            )),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CryptoError::Keychain(e.to_string())),
        }
    }
    pub fn delete_master_key() -> Result<(), CryptoError> {
        let e = Self::entry()?;
        match e.delete_password() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CryptoError::Keychain(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = derive_master_key("correct horse battery staple", &[1u8; 16]).unwrap();
        let payload = encrypt_note(key.as_bytes(), "hello secret world").unwrap();
        let back = decrypt_note(key.as_bytes(), &payload).unwrap();
        assert_eq!(back, "hello secret world");
    }

    #[test]
    fn ciphertext_does_not_contain_plaintext() {
        let key = derive_master_key("pass", &[2u8; 16]).unwrap();
        let payload = encrypt_note(key.as_bytes(), "SUPER_SECRET_MARKER").unwrap();
        // The base64 ciphertext must not contain the plaintext bytes.
        let raw = STANDARD.decode(&payload.ciphertext).unwrap();
        assert!(!contains_subslice(&raw, b"SUPER_SECRET_MARKER"));
        // And the serialized payload must not either.
        let json = payload_to_bytes(&payload).unwrap();
        assert!(!contains_subslice(&json, b"SUPER_SECRET_MARKER"));
    }

    #[test]
    fn wrong_key_fails_and_is_detected() {
        let key_a = derive_master_key("alpha", &[3u8; 16]).unwrap();
        let key_b = derive_master_key("beta", &[4u8; 16]).unwrap();
        let payload = encrypt_note(key_a.as_bytes(), "top secret").unwrap();
        let err = decrypt_note(key_b.as_bytes(), &payload).unwrap_err();
        assert!(matches!(err, CryptoError::Decrypt(_)));
    }

    #[test]
    fn tampered_ciphertext_fails() {
        let key = derive_master_key("pass", &[5u8; 16]).unwrap();
        let mut payload = encrypt_note(key.as_bytes(), "data").unwrap();
        let mut raw = STANDARD.decode(&payload.ciphertext).unwrap();
        raw[0] ^= 0xFF;
        payload.ciphertext = STANDARD.encode(&raw);
        assert!(decrypt_note(key.as_bytes(), &payload).is_err());
    }

    #[test]
    fn derive_master_key_deterministic() {
        let a = derive_master_key("passphrase", &[6u8; 16]).unwrap();
        let b = derive_master_key("passphrase", &[6u8; 16]).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert_eq!(a.as_bytes().len(), 32);
    }

    #[test]
    fn generate_salt_is_random() {
        let a = generate_salt();
        let b = generate_salt();
        assert_ne!(a, b);
    }

    fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }
}

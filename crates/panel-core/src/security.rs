use std::{collections::BTreeMap, fs, path::Path};

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use base64::{Engine, engine::general_purpose};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

const TOKEN_BYTES: usize = 32;
const SALT_BYTES: usize = 16;
const NONCE_BYTES: usize = 12;
const KEY_BYTES: usize = 32;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("invalid password hashing parameters")]
    InvalidPasswordParameters,
    #[error("password hashing failed")]
    PasswordHash,
    #[error("stored password hash is invalid")]
    InvalidPasswordHash,
    #[error("secure random generation failed")]
    RandomGeneration,
    #[error("master key file could not be read")]
    MasterKeyFile,
    #[error("master key file is invalid")]
    InvalidMasterKeyFile,
    #[error("master key version {0} is unavailable")]
    UnknownKeyVersion(u32),
    #[error("secret encryption failed")]
    Encryption,
    #[error("secret decryption failed")]
    Decryption,
}

pub type Result<T> = std::result::Result<T, SecurityError>;

#[derive(Debug, Clone)]
pub struct PasswordEngine {
    memory_cost_kib: u32,
    iterations: u32,
    parallelism: u32,
}

impl PasswordEngine {
    pub const fn production() -> Self {
        Self {
            memory_cost_kib: 19 * 1024,
            iterations: 2,
            parallelism: 1,
        }
    }

    pub const fn new(memory_cost_kib: u32, iterations: u32, parallelism: u32) -> Self {
        Self {
            memory_cost_kib,
            iterations,
            parallelism,
        }
    }

    pub fn hash_password(&self, password: &str) -> Result<String> {
        let mut salt = [0_u8; SALT_BYTES];
        fill_random(&mut salt)?;
        let salt = SaltString::encode_b64(&salt).map_err(|_| SecurityError::PasswordHash)?;
        self.argon2()?
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|_| SecurityError::PasswordHash)
    }

    pub fn verify_password(&self, password: &str, encoded_hash: &str) -> Result<bool> {
        let hash =
            PasswordHash::new(encoded_hash).map_err(|_| SecurityError::InvalidPasswordHash)?;
        Ok(self
            .argon2()?
            .verify_password(password.as_bytes(), &hash)
            .is_ok())
    }

    fn argon2(&self) -> Result<Argon2<'static>> {
        let parameters = Params::new(
            self.memory_cost_kib,
            self.iterations,
            self.parallelism,
            Some(32),
        )
        .map_err(|_| SecurityError::InvalidPasswordParameters)?;
        Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, parameters))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedSecret {
    pub key_version: u32,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

#[derive(Clone)]
pub struct SecretCipher {
    active_version: u32,
    keys: BTreeMap<u32, [u8; KEY_BYTES]>,
}

impl SecretCipher {
    pub fn from_file(path: &Path) -> Result<Self> {
        let document = fs::read_to_string(path).map_err(|_| SecurityError::MasterKeyFile)?;
        Self::from_json(&document)
    }

    pub fn from_json(document: &str) -> Result<Self> {
        let document: MasterKeyDocument =
            serde_json::from_str(document).map_err(|_| SecurityError::InvalidMasterKeyFile)?;
        let mut keys = BTreeMap::new();
        for (version, encoded_key) in document.keys {
            let version = version
                .parse::<u32>()
                .map_err(|_| SecurityError::InvalidMasterKeyFile)?;
            if version == 0 {
                return Err(SecurityError::InvalidMasterKeyFile);
            }
            let decoded = general_purpose::STANDARD
                .decode(encoded_key)
                .map_err(|_| SecurityError::InvalidMasterKeyFile)?;
            let key: [u8; KEY_BYTES] = decoded
                .try_into()
                .map_err(|_| SecurityError::InvalidMasterKeyFile)?;
            if keys.insert(version, key).is_some() {
                return Err(SecurityError::InvalidMasterKeyFile);
            }
        }
        if document.active_version == 0 || !keys.contains_key(&document.active_version) {
            return Err(SecurityError::InvalidMasterKeyFile);
        }
        Ok(Self {
            active_version: document.active_version,
            keys,
        })
    }

    pub const fn active_version(&self) -> u32 {
        self.active_version
    }

    pub fn encrypt(&self, plaintext: &[u8], aad: &[u8]) -> Result<EncryptedSecret> {
        let key = self
            .keys
            .get(&self.active_version)
            .ok_or(SecurityError::UnknownKeyVersion(self.active_version))?;
        let cipher =
            Aes256Gcm::new_from_slice(key).map_err(|_| SecurityError::InvalidMasterKeyFile)?;
        let mut nonce = [0_u8; NONCE_BYTES];
        fill_random(&mut nonce)?;
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| SecurityError::Encryption)?;
        Ok(EncryptedSecret {
            key_version: self.active_version,
            nonce: nonce.to_vec(),
            ciphertext,
        })
    }

    pub fn decrypt(&self, secret: &EncryptedSecret, aad: &[u8]) -> Result<Vec<u8>> {
        let key = self
            .keys
            .get(&secret.key_version)
            .ok_or(SecurityError::UnknownKeyVersion(secret.key_version))?;
        let nonce: [u8; NONCE_BYTES] = secret
            .nonce
            .as_slice()
            .try_into()
            .map_err(|_| SecurityError::Decryption)?;
        let cipher =
            Aes256Gcm::new_from_slice(key).map_err(|_| SecurityError::InvalidMasterKeyFile)?;
        cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &secret.ciphertext,
                    aad,
                },
            )
            .map_err(|_| SecurityError::Decryption)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MasterKeyDocument {
    active_version: u32,
    keys: BTreeMap<String, String>,
}

pub fn generate_token() -> Result<String> {
    let mut token = [0_u8; TOKEN_BYTES];
    fill_random(&mut token)?;
    Ok(general_purpose::URL_SAFE_NO_PAD.encode(token))
}

pub fn sha256(value: &[u8]) -> Vec<u8> {
    Sha256::digest(value).to_vec()
}

pub fn csrf_hash(session_id: &str, csrf_token: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(session_id.as_bytes());
    hasher.update([0]);
    hasher.update(csrf_token.as_bytes());
    hasher.finalize().to_vec()
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len() && bool::from(left.ct_eq(right))
}

pub fn normalize_username(username: &str) -> String {
    username
        .trim()
        .nfkc()
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn normalize_email(email: &str) -> String {
    email.trim().nfkc().flat_map(char::to_lowercase).collect()
}

fn fill_random(output: &mut [u8]) -> Result<()> {
    getrandom::fill(output).map_err(|_| SecurityError::RandomGeneration)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_document(active_version: u32, versions: &[(u32, u8)]) -> String {
        let keys = versions
            .iter()
            .map(|(version, byte)| {
                (
                    version.to_string(),
                    general_purpose::STANDARD.encode([*byte; KEY_BYTES]),
                )
            })
            .collect::<BTreeMap<_, _>>();
        serde_json::json!({
            "active_version": active_version,
            "keys": keys,
        })
        .to_string()
    }

    #[test]
    fn passwords_use_argon2id_and_verify() {
        let engine = PasswordEngine::new(8, 1, 1);
        let hash = engine
            .hash_password("correct horse battery staple")
            .unwrap();

        assert!(hash.starts_with("$argon2id$v=19$"));
        assert!(
            engine
                .verify_password("correct horse battery staple", &hash)
                .unwrap()
        );
        assert!(!engine.verify_password("wrong", &hash).unwrap());
    }

    #[test]
    fn encrypted_secrets_require_the_correct_key_and_aad() {
        let cipher = SecretCipher::from_json(&key_document(2, &[(1, 7), (2, 9)])).unwrap();
        let encrypted = cipher.encrypt(b"top secret", b"environment:row-1").unwrap();

        assert_eq!(encrypted.key_version, 2);
        assert_eq!(
            cipher.decrypt(&encrypted, b"environment:row-1").unwrap(),
            b"top secret"
        );
        assert!(cipher.decrypt(&encrypted, b"environment:row-2").is_err());

        let wrong_cipher = SecretCipher::from_json(&key_document(2, &[(2, 3)])).unwrap();
        assert!(
            wrong_cipher
                .decrypt(&encrypted, b"environment:row-1")
                .is_err()
        );

        let mut unknown_version = encrypted.clone();
        unknown_version.key_version = 99;
        assert!(matches!(
            cipher.decrypt(&unknown_version, b"environment:row-1"),
            Err(SecurityError::UnknownKeyVersion(99))
        ));

        let mut invalid_nonce = encrypted;
        invalid_nonce.nonce.pop();
        assert!(matches!(
            cipher.decrypt(&invalid_nonce, b"environment:row-1"),
            Err(SecurityError::Decryption)
        ));
    }

    #[test]
    fn old_key_versions_remain_decryptable_during_rotation() {
        let old_cipher = SecretCipher::from_json(&key_document(1, &[(1, 7)])).unwrap();
        let encrypted = old_cipher
            .encrypt(b"rotating", b"credential:row-1")
            .unwrap();
        let rotated_cipher = SecretCipher::from_json(&key_document(2, &[(1, 7), (2, 9)])).unwrap();

        assert_eq!(
            rotated_cipher
                .decrypt(&encrypted, b"credential:row-1")
                .unwrap(),
            b"rotating"
        );
    }

    #[test]
    fn identifiers_are_nfkc_normalized_and_lowercased() {
        assert_eq!(normalize_username("  Ａdmin  "), "admin");
        assert_eq!(normalize_email(" Test@Example.COM "), "test@example.com");
    }
}

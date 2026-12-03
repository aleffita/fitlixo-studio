use std::sync::OnceLock;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use rsa::pkcs8::DecodePrivateKey;
use rsa::{Oaep, RsaPrivateKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub use crate::domain::string_ids::sid;

const ENCRYPTED_VAULT_BYTES: &[u8] = include_bytes!("../../../../assets/strings_vault.bin");
const RELEASE_MASTER_JSON: &str = include_str!("../../../../certs/fitlixo-master.json");

#[derive(Deserialize)]
struct MasterCertRef {
    root_sha256: String,
    leaf_sha256: String,
    root_cert_pem: String,
}

static DECRYPTED_STRINGS: OnceLock<Vec<String>> = OnceLock::new();

fn take_chunk<'a>(cursor: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    if cursor.len() < len {
        return None;
    }
    let (head, rest) = cursor.split_at(len);
    *cursor = rest;
    Some(head)
}

fn take_u32(cursor: &mut &[u8]) -> Option<u32> {
    let b = take_chunk(cursor, 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn decrypt_vault() -> Vec<String> {
    let cert: MasterCertRef = serde_json::from_str(RELEASE_MASTER_JSON)
        .expect("Invalid embedded release master certificate");

    let mut seed_hasher = Sha256::new();
    seed_hasher.update(b"FITLIXO_STRING_VAULT_V1");
    seed_hasher.update(cert.root_sha256.as_bytes());
    seed_hasher.update(cert.leaf_sha256.as_bytes());
    seed_hasher.update(cert.root_cert_pem.as_bytes());
    let release_kek_bytes: [u8; 32] = seed_hasher.finalize().into();

    let mut cursor = ENCRYPTED_VAULT_BYTES;
    let data_nonce = take_chunk(&mut cursor, 12).expect("vault header truncated");
    let cipher_len = take_u32(&mut cursor).expect("cipher len truncated") as usize;
    let strings_cipher = take_chunk(&mut cursor, cipher_len).expect("cipher truncated");

    let rsa_nonce = take_chunk(&mut cursor, 12).expect("rsa nonce truncated");
    let rsa_len = take_u32(&mut cursor).expect("rsa len truncated") as usize;
    let wrapped_rsa = take_chunk(&mut cursor, rsa_len).expect("wrapped rsa truncated");

    let dek_len = take_u32(&mut cursor).expect("dek len truncated") as usize;
    let wrapped_dek = take_chunk(&mut cursor, dek_len).expect("wrapped dek truncated");

    let kek_aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&release_kek_bytes));
    let rsa_der = kek_aes
        .decrypt(Nonce::from_slice(rsa_nonce), wrapped_rsa)
        .expect("Release RSA key unwrap failed");
    let priv_key = RsaPrivateKey::from_pkcs8_der(&rsa_der).expect("PKCS8 RSA decode failed");

    let dek = priv_key
        .decrypt(Oaep::new::<Sha256>(), wrapped_dek)
        .expect("RSA-OAEP DEK decrypt failed");

    let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&dek));
    let plain_blob = aes
        .decrypt(Nonce::from_slice(data_nonce), strings_cipher)
        .expect("AES-256-GCM string vault decrypt failed");

    let mut pcur = plain_blob.as_slice();
    let count = take_u32(&mut pcur).expect("count missing") as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let slen = take_u32(&mut pcur).expect("string len missing") as usize;
        let sbytes = take_chunk(&mut pcur, slen).expect("string bytes missing");
        out.push(String::from_utf8_lossy(sbytes).into_owned());
    }
    out
}

/// Returns a decrypted string from `assets/strings_vault.bin` verified against `fitlixo-master.json`.
pub fn sv(id: usize) -> &'static str {
    let table = DECRYPTED_STRINGS.get_or_init(decrypt_vault);
    table.get(id).map(String::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_rsa_vault_decrypts_cleanly() {
        assert!(!sv(sid::APP_NAME).is_empty());
        assert_eq!(sv(sid::CLI_CONSOLE_FLAG).len(), 9);
        // Confirm protected protocol tokens do not exist unencrypted inside the committed vault binary.
        assert!(!ENCRYPTED_VAULT_BYTES.windows(8).any(|w| w == b"series-s"));
        assert!(
            !ENCRYPTED_VAULT_BYTES
                .windows(11)
                .any(|w| w == b"performance")
        );
    }
}

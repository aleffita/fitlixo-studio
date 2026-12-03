use std::sync::OnceLock;

use crate::domain::encrypted_blob::{decrypt_blob, take_chunk, take_u32};
pub use crate::domain::string_ids::sid;

const ENCRYPTED_VAULT_BYTES: &[u8] = include_bytes!("../../../../assets/strings_vault.bin");

static DECRYPTED_STRINGS: OnceLock<Vec<String>> = OnceLock::new();

fn decrypt_vault() -> Vec<String> {
    let plain_blob = decrypt_blob(ENCRYPTED_VAULT_BYTES).expect("String vault decrypt failed");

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

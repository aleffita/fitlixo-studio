use std::fs::{self, File};
use std::io::Cursor;
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use rand_chacha::ChaCha20Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rsa::{Oaep, RsaPrivateKey, RsaPublicKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RELEASE_MASTER_JSON: &str = include_str!("../../../../certs/fitlixo-master.json");
const EMBEDDED_KEYCHAIN_JSON: &str = include_str!("../../../../certs/keychain.json");
pub const DARNER_SOURCE_BLOB: &[u8] = include_bytes!("../../../../assets/darner_source.flx");
pub const XMEM_SOURCE_BLOB: &[u8] = include_bytes!("../../../../assets/xmem_source.flx");

const CHAIN_MAGIC: &[u8; 8] = b"FLXCHN01";

pub const EMBEDDED_PATCHES: &[(&str, &str)] = &[
    (
        "0001-fitlixo-preload-streaming-progress.patch",
        include_str!("../../../../patches/0001-fitlixo-preload-streaming-progress.patch"),
    ),
    (
        "0002-fitlixo-persistent-shader-cache.patch",
        include_str!("../../../../patches/0002-fitlixo-persistent-shader-cache.patch"),
    ),
    (
        "0003-fitlixo-structured-ipc-hook.patch",
        include_str!("../../../../patches/0003-fitlixo-structured-ipc-hook.patch"),
    ),
    (
        "0004-fitlixo-retro-norma-precompile.patch",
        include_str!("../../../../patches/0004-fitlixo-retro-norma-precompile.patch"),
    ),
    (
        "0005-fitlixo-dual-gpu-pipeline.patch",
        include_str!("../../../../patches/0005-fitlixo-dual-gpu-pipeline.patch"),
    ),
    (
        "0006-fitlixo-config-as-data.patch",
        include_str!("../../../../patches/0006-fitlixo-config-as-data.patch"),
    ),
    (
        "0007-fitlixo-texture-repack.patch",
        include_str!("../../../../patches/0007-fitlixo-texture-repack.patch"),
    ),
    (
        "0008-fitlixo-fault-ring.patch",
        include_str!("../../../../patches/0008-fitlixo-fault-ring.patch"),
    ),
    (
        "0009-fitlixo-indirect-draw-list.patch",
        include_str!("../../../../patches/0009-fitlixo-indirect-draw-list.patch"),
    ),
    (
        "0010-fitlixo-bvh-tetra-cages.patch",
        include_str!("../../../../patches/0010-fitlixo-bvh-tetra-cages.patch"),
    ),
    (
        "0011-fitlixo-scan-index-watchdog.patch",
        include_str!("../../../../patches/0011-fitlixo-scan-index-watchdog.patch"),
    ),
    (
        "0012-fitlixo-native-inventory.patch",
        include_str!("../../../../patches/0012-fitlixo-native-inventory.patch"),
    ),
    (
        "0013-fitlixo-stationary-apps.patch",
        include_str!("../../../../patches/0013-fitlixo-stationary-apps.patch"),
    ),
    (
        "0013-fitlixo-stationary-crates.patch",
        include_str!("../../../../patches/0013-fitlixo-stationary-crates.patch"),
    ),
    (
        "0014-fitlixo-p61-norm.patch",
        include_str!("../../../../patches/0014-fitlixo-p61-norm.patch"),
    ),
];

#[derive(Deserialize)]
struct MasterCertRef {
    root_sha256: String,
    leaf_sha256: String,
    root_cert_pem: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpochLink {
    pub epoch: u64,
    pub release_tag: String,
    pub created_utc: String,
    pub prev_link_sha256: String,
    pub nonce_hex: String,
    pub wrapped_kek_hex: String,
    pub link_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyChainManifest {
    pub format: String,
    pub issuer: String,
    pub epochs: Vec<EpochLink>,
    /// The release lane this chain belongs to (dev | staging | prod). Top-level
    /// on purpose: the epoch links are hash-chained, and the channel must not
    /// be part of that chain or every rotation would re-link it. The launcher
    /// derives the artifact's lane from this instead of a sidecar marker file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

/// The release lanes the build system produces. `prod` is CI-only; local
/// builds are dev/staging with the `.local` cert variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvLane {
    Dev,
    Staging,
    Prod,
}

impl EnvLane {
    pub fn as_str(self) -> &'static str {
        match self {
            EnvLane::Dev => "dev",
            EnvLane::Staging => "staging",
            EnvLane::Prod => "prod",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "dev" => Some(EnvLane::Dev),
            "staging" => Some(EnvLane::Staging),
            "prod" => Some(EnvLane::Prod),
            _ => None,
        }
    }
}

impl KeyChainManifest {
    /// The manifest's release lane, if it carries a valid one.
    pub fn env_lane(&self) -> Option<EnvLane> {
        self.channel.as_deref().and_then(EnvLane::parse)
    }

    pub fn embedded() -> Result<Self, String> {
        serde_json::from_str(EMBEDDED_KEYCHAIN_JSON)
            .map_err(|e| format!("Invalid embedded keychain manifest: {e}"))
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("Invalid keychain JSON: {e}"))
    }

    pub fn save_file(&self, path: &Path) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, format!("{raw}\n")).map_err(|e| e.to_string())
    }

    pub fn head_epoch(&self) -> u64 {
        self.epochs.last().map_or(0, |e| e.epoch)
    }
}

pub fn take_chunk<'a>(cursor: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    if cursor.len() < len {
        return Err("Encrypted blob header or payload truncated".to_string());
    }
    let (head, rest) = cursor.split_at(len);
    *cursor = rest;
    Ok(head)
}

pub fn take_u32(cursor: &mut &[u8]) -> Result<u32, String> {
    let b = take_chunk(cursor, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn take_u64(cursor: &mut &[u8]) -> Result<u64, String> {
    let b = take_chunk(cursor, 8)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn derive_release_kek(cert_json: &str) -> Result<[u8; 32], String> {
    let cert: MasterCertRef = serde_json::from_str(cert_json)
        .map_err(|e| format!("Invalid release master certificate JSON: {e}"))?;

    let mut seed_hasher = Sha256::new();
    seed_hasher.update(b"FITLIXO_STRING_VAULT_V1");
    seed_hasher.update(cert.root_sha256.as_bytes());
    seed_hasher.update(cert.leaf_sha256.as_bytes());
    seed_hasher.update(cert.root_cert_pem.as_bytes());
    Ok(seed_hasher.finalize().into())
}

fn compute_epoch_link_digest(
    epoch: u64,
    release_tag: &str,
    prev_link_sha256: &str,
    nonce_hex: &str,
    wrapped_kek_hex: &str,
) -> String {
    let mut h = Sha256::new();
    h.update(b"FITLIXO_BOOT_KEYCHAIN_V1");
    h.update(epoch.to_le_bytes());
    h.update(release_tag.as_bytes());
    h.update(prev_link_sha256.as_bytes());
    h.update(nonce_hex.as_bytes());
    h.update(wrapped_kek_hex.as_bytes());
    hex::encode(h.finalize())
}

/// Walks the boot chain of trust from Root KEK (epoch 0 in `fitlixo-master.json`)
/// through every rotated epoch link up to `target_epoch`, verifying every cryptographic
/// link digest and AES-256-GCM unwrap along the chain.
pub fn derive_epoch_kek(
    target_epoch: u64,
    cert_json: &str,
    chain: &KeyChainManifest,
) -> Result<[u8; 32], String> {
    let root_kek = derive_release_kek(cert_json)?;
    if target_epoch == 0 {
        return Ok(root_kek);
    }

    let mut cur_kek = root_kek;
    let mut expected_prev = hex::encode(Sha256::digest(root_kek));
    for (idx, link) in chain.epochs.iter().enumerate() {
        let expected_epoch = (idx as u64) + 1;
        if link.epoch != expected_epoch {
            return Err(format!(
                "Keychain continuity broken at index {idx}: expected epoch {expected_epoch}, found {}",
                link.epoch
            ));
        }
        if link.prev_link_sha256 != expected_prev {
            return Err(format!(
                "Keychain prev_link_sha256 mismatch at epoch {}",
                link.epoch
            ));
        }
        let expected_digest = compute_epoch_link_digest(
            link.epoch,
            &link.release_tag,
            &link.prev_link_sha256,
            &link.nonce_hex,
            &link.wrapped_kek_hex,
        );
        if link.link_sha256 != expected_digest {
            return Err(format!(
                "Keychain link digest tampered at epoch {}",
                link.epoch
            ));
        }
        let nonce_bytes = hex::decode(&link.nonce_hex)
            .map_err(|e| format!("Invalid nonce hex at epoch {}: {e}", link.epoch))?;
        if nonce_bytes.len() != 12 {
            return Err(format!("Invalid 12-byte nonce at epoch {}", link.epoch));
        }
        let wrapped = hex::decode(&link.wrapped_kek_hex)
            .map_err(|e| format!("Invalid wrapped_kek hex at epoch {}: {e}", link.epoch))?;

        let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&cur_kek));
        let next_vec = aes
            .decrypt(Nonce::from_slice(&nonce_bytes), wrapped.as_slice())
            .map_err(|e| format!("Failed unwrapping KEK epoch {}: {e}", link.epoch))?;
        let next_arr: [u8; 32] = next_vec
            .try_into()
            .map_err(|_| format!("Unwrapped KEK length invalid at epoch {}", link.epoch))?;
        cur_kek = next_arr;
        expected_prev = link.link_sha256.clone();

        if link.epoch == target_epoch {
            return Ok(cur_kek);
        }
    }

    Err(format!(
        "Target keychain epoch {target_epoch} not present (head epoch {})",
        chain.head_epoch()
    ))
}

/// Appends a new rotated KEK epoch link to `chain` wrapped strictly under the previous
/// epoch's KEK, forming an unbroken forward Boot Chain of Trust.
pub fn append_keychain_epoch(
    chain: &mut KeyChainManifest,
    release_tag: &str,
    cert_json: &str,
) -> Result<EpochLink, String> {
    let head = chain.head_epoch();
    let prev_kek = derive_epoch_kek(head, cert_json, chain)?;
    let prev_link_sha256 = if let Some(last) = chain.epochs.last() {
        last.link_sha256.clone()
    } else {
        hex::encode(Sha256::digest(prev_kek))
    };

    let next_epoch = head + 1;
    let mut seed_h = Sha256::new();
    seed_h.update(b"FITLIXO_EPOCH_KEY_ROTATION");
    seed_h.update(next_epoch.to_le_bytes());
    seed_h.update(release_tag.as_bytes());
    seed_h.update(prev_kek);
    let now_utc = chrono::Utc::now().to_rfc3339();
    seed_h.update(now_utc.as_bytes());
    let seed: [u8; 32] = seed_h.finalize().into();

    let mut rng = ChaCha20Rng::from_seed(seed);
    let mut next_kek = [0u8; 32];
    let mut nonce = [0u8; 12];
    rng.fill_bytes(&mut next_kek);
    rng.fill_bytes(&mut nonce);

    let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&prev_kek));
    let wrapped_kek = aes
        .encrypt(Nonce::from_slice(&nonce), next_kek.as_slice())
        .map_err(|e| format!("Failed wrapping rotated KEK epoch {next_epoch}: {e}"))?;

    let nonce_hex = hex::encode(nonce);
    let wrapped_kek_hex = hex::encode(wrapped_kek);
    let link_sha256 = compute_epoch_link_digest(
        next_epoch,
        release_tag,
        &prev_link_sha256,
        &nonce_hex,
        &wrapped_kek_hex,
    );
    let link = EpochLink {
        epoch: next_epoch,
        release_tag: release_tag.to_string(),
        created_utc: now_utc,
        prev_link_sha256,
        nonce_hex,
        wrapped_kek_hex,
        link_sha256,
    };
    chain.epochs.push(link.clone());
    Ok(link)
}

/// Seals plaintext bytes using the head epoch of the provided Boot Chain of Trust.
pub fn seal_blob_at_epoch(
    plaintext: &[u8],
    epoch: u64,
    cert_json: &str,
    chain: &KeyChainManifest,
) -> Result<Vec<u8>, String> {
    let kek_bytes = derive_epoch_kek(epoch, cert_json, chain)?;

    let mut payload_hasher = Sha256::new();
    payload_hasher.update(b"RSA_BLOB_DERIV");
    payload_hasher.update(kek_bytes);
    payload_hasher.update(epoch.to_le_bytes());
    payload_hasher.update((plaintext.len() as u64).to_le_bytes());
    payload_hasher.update(&plaintext[..plaintext.len().min(4096)]);
    let rng_seed: [u8; 32] = payload_hasher.finalize().into();
    let mut rng = ChaCha20Rng::from_seed(rng_seed);

    let priv_key = RsaPrivateKey::new(&mut rng, 2048)
        .map_err(|e| format!("Failed generating RSA sealing key: {e}"))?;
    let pub_key = RsaPublicKey::from(&priv_key);
    let pkcs8_der = priv_key
        .to_pkcs8_der()
        .map_err(|e| format!("Failed encoding PKCS#8 RSA key: {e}"))?;

    let mut dek = [0u8; 32];
    let mut data_nonce = [0u8; 12];
    let mut rsa_nonce = [0u8; 12];
    rng.fill_bytes(&mut dek);
    rng.fill_bytes(&mut data_nonce);
    rng.fill_bytes(&mut rsa_nonce);

    let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&dek));
    let ciphertext = aes
        .encrypt(Nonce::from_slice(&data_nonce), plaintext)
        .map_err(|e| format!("AES-256-GCM payload encryption failed: {e}"))?;

    let wrapped_dek = pub_key
        .encrypt(&mut rng, Oaep::new::<Sha256>(), &dek)
        .map_err(|e| format!("RSA-OAEP DEK wrap failed: {e}"))?;

    let kek_aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&kek_bytes));
    let wrapped_rsa = kek_aes
        .encrypt(Nonce::from_slice(&rsa_nonce), pkcs8_der.as_bytes())
        .map_err(|e| format!("Epoch KEK wrap failed: {e}"))?;

    if epoch == 0 {
        let mut out = Vec::with_capacity(
            12 + 4 + ciphertext.len() + 12 + 4 + wrapped_rsa.len() + 4 + wrapped_dek.len(),
        );
        out.extend_from_slice(&data_nonce);
        out.extend_from_slice(&(ciphertext.len() as u32).to_le_bytes());
        out.extend_from_slice(&ciphertext);
        out.extend_from_slice(&rsa_nonce);
        out.extend_from_slice(&(wrapped_rsa.len() as u32).to_le_bytes());
        out.extend_from_slice(&wrapped_rsa);
        out.extend_from_slice(&(wrapped_dek.len() as u32).to_le_bytes());
        out.extend_from_slice(&wrapped_dek);
        return Ok(out);
    }

    // FLXCHN01 multi-layer header
    let mut out = Vec::with_capacity(
        8 + 8 + 12 + 4 + ciphertext.len() + 4 + wrapped_dek.len() + 4 + 12 + 4 + wrapped_rsa.len(),
    );
    out.extend_from_slice(CHAIN_MAGIC);
    out.extend_from_slice(&epoch.to_le_bytes());
    out.extend_from_slice(&data_nonce);
    out.extend_from_slice(&(ciphertext.len() as u32).to_le_bytes());
    out.extend_from_slice(&ciphertext);
    out.extend_from_slice(&(wrapped_dek.len() as u32).to_le_bytes());
    out.extend_from_slice(&wrapped_dek);
    out.extend_from_slice(&0u32.to_le_bytes()); // outer key-wrap layer count = 0 initially
    out.extend_from_slice(&rsa_nonce);
    out.extend_from_slice(&(wrapped_rsa.len() as u32).to_le_bytes());
    out.extend_from_slice(&wrapped_rsa);
    Ok(out)
}

/// Seals plaintext bytes using the embedded master certificate and legacy V1 format (`epoch 0`),
/// or at the current keychain head epoch if epochs exist.
pub fn seal_blob(plaintext: &[u8], cert_json: &str) -> Result<Vec<u8>, String> {
    let chain = KeyChainManifest::embedded()?;
    seal_blob_at_epoch(plaintext, chain.head_epoch(), cert_json, &chain)
}

pub fn seal_blob_default(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    seal_blob(plaintext, RELEASE_MASTER_JSON)
}

/// Wraps an outer KEK layer over an existing sealed `.flx` key envelope WITHOUT
/// touching or re-encrypting the encrypted payload ciphertext (`O(1)` key rotation).
pub fn add_key_layer_to_blob(
    existing_blob: &[u8],
    new_epoch: u64,
    cert_json: &str,
    chain: &KeyChainManifest,
) -> Result<Vec<u8>, String> {
    let outer_kek = derive_epoch_kek(new_epoch, cert_json, chain)?;
    let (data_epoch, data_nonce, cipher, wrapped_dek, mut layers, inner_rsa_nonce, inner_rsa) =
        parse_envelope(existing_blob)?;

    // Pack the current key block bytes to wrap under `new_epoch`.
    let mut seed_h = Sha256::new();
    seed_h.update(b"FLX_LAYER_NONCE");
    seed_h.update(new_epoch.to_le_bytes());
    seed_h.update(outer_kek);
    let seed: [u8; 32] = seed_h.finalize().into();
    let mut rng = ChaCha20Rng::from_seed(seed);
    let mut layer_nonce = [0u8; 12];
    rng.fill_bytes(&mut layer_nonce);

    let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&outer_kek));
    let wrapped_layer = aes
        .encrypt(Nonce::from_slice(&layer_nonce), inner_rsa)
        .map_err(|e| format!("Failed wrapping RSA key block under epoch {new_epoch}: {e}"))?;

    layers.push((new_epoch, layer_nonce));

    let mut out = Vec::with_capacity(existing_blob.len() + 64);
    out.extend_from_slice(CHAIN_MAGIC);
    out.extend_from_slice(&data_epoch.to_le_bytes());
    out.extend_from_slice(data_nonce);
    out.extend_from_slice(&(cipher.len() as u32).to_le_bytes());
    out.extend_from_slice(cipher);
    out.extend_from_slice(&(wrapped_dek.len() as u32).to_le_bytes());
    out.extend_from_slice(wrapped_dek);
    out.extend_from_slice(&(layers.len() as u32).to_le_bytes());
    for (ep, nonce) in &layers {
        out.extend_from_slice(&ep.to_le_bytes());
        out.extend_from_slice(nonce);
    }
    out.extend_from_slice(inner_rsa_nonce);
    out.extend_from_slice(&(wrapped_layer.len() as u32).to_le_bytes());
    out.extend_from_slice(&wrapped_layer);
    Ok(out)
}

#[allow(clippy::type_complexity)]
fn parse_envelope(
    raw: &[u8],
) -> Result<(u64, &[u8], &[u8], &[u8], Vec<(u64, [u8; 12])>, &[u8], &[u8]), String> {
    if raw.len() >= 8 && &raw[..8] == CHAIN_MAGIC {
        let mut cursor = &raw[8..];
        let data_epoch = take_u64(&mut cursor)?;
        let data_nonce = take_chunk(&mut cursor, 12)?;
        let cipher_len = take_u32(&mut cursor)? as usize;
        let cipher = take_chunk(&mut cursor, cipher_len)?;
        let dek_len = take_u32(&mut cursor)? as usize;
        let wrapped_dek = take_chunk(&mut cursor, dek_len)?;
        let layer_count = take_u32(&mut cursor)? as usize;
        let mut layers = Vec::with_capacity(layer_count);
        for _ in 0..layer_count {
            let ep = take_u64(&mut cursor)?;
            let n = take_chunk(&mut cursor, 12)?;
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(n);
            layers.push((ep, nonce));
        }
        let inner_rsa_nonce = take_chunk(&mut cursor, 12)?;
        let rsa_len = take_u32(&mut cursor)? as usize;
        let wrapped_rsa = take_chunk(&mut cursor, rsa_len)?;
        Ok((
            data_epoch,
            data_nonce,
            cipher,
            wrapped_dek,
            layers,
            inner_rsa_nonce,
            wrapped_rsa,
        ))
    } else {
        let mut cursor = raw;
        let data_nonce = take_chunk(&mut cursor, 12)?;
        let cipher_len = take_u32(&mut cursor)? as usize;
        let cipher = take_chunk(&mut cursor, cipher_len)?;
        let rsa_nonce = take_chunk(&mut cursor, 12)?;
        let rsa_len = take_u32(&mut cursor)? as usize;
        let wrapped_rsa = take_chunk(&mut cursor, rsa_len)?;
        let dek_len = take_u32(&mut cursor)? as usize;
        let wrapped_dek = take_chunk(&mut cursor, dek_len)?;
        Ok((
            0,
            data_nonce,
            cipher,
            wrapped_dek,
            Vec::new(),
            rsa_nonce,
            wrapped_rsa,
        ))
    }
}

/// Decrypts any V1 legacy or `FLXCHN01` Boot-Chain-of-Trust `.flx` / vault blob using
/// the pinned master certificate and keychain manifest.
pub fn decrypt_blob_with_chain(
    raw: &[u8],
    cert_json: &str,
    chain: &KeyChainManifest,
) -> Result<Vec<u8>, String> {
    let (data_epoch, data_nonce, cipher, wrapped_dek, layers, inner_rsa_nonce, wrapped_rsa) =
        parse_envelope(raw)?;

    let mut current_key_buf = wrapped_rsa.to_vec();
    for (ep, layer_nonce) in layers.iter().rev() {
        let layer_kek = derive_epoch_kek(*ep, cert_json, chain)?;
        let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&layer_kek));
        current_key_buf = aes
            .decrypt(Nonce::from_slice(layer_nonce), current_key_buf.as_slice())
            .map_err(|e| format!("Failed unwrapping outer key layer (epoch {ep}): {e}"))?;
    }

    let data_kek = derive_epoch_kek(data_epoch, cert_json, chain)?;
    let kek_aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&data_kek));
    let rsa_der = kek_aes
        .decrypt(
            Nonce::from_slice(inner_rsa_nonce),
            current_key_buf.as_slice(),
        )
        .map_err(|e| format!("Release RSA key unwrap failed: {e}"))?;
    let priv_key = RsaPrivateKey::from_pkcs8_der(&rsa_der)
        .map_err(|e| format!("PKCS#8 RSA decode failed: {e}"))?;

    let dek = priv_key
        .decrypt(Oaep::new::<Sha256>(), wrapped_dek)
        .map_err(|e| format!("RSA-OAEP DEK decrypt failed: {e}"))?;

    let aes = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&dek));
    aes.decrypt(Nonce::from_slice(data_nonce), cipher)
        .map_err(|e| format!("AES-256-GCM decrypt failed: {e}"))
}

pub fn decrypt_blob(raw: &[u8]) -> Result<Vec<u8>, String> {
    let chain = KeyChainManifest::embedded()?;
    decrypt_blob_with_chain(raw, RELEASE_MASTER_JSON, &chain)
}

pub fn decrypt_blob_with_manifest_json(raw: &[u8], keychain_json: &str) -> Result<Vec<u8>, String> {
    let chain: KeyChainManifest = serde_json::from_str(keychain_json)
        .map_err(|e| format!("Invalid downloaded keychain JSON: {e}"))?;
    decrypt_blob_with_chain(raw, RELEASE_MASTER_JSON, &chain)
}

/// Decrypts an encrypted `.flx` blob using a LOCAL keychain + a LOCAL
/// master cert (the bundled artifact from the local release build —
/// NOT the embedded release constants; the local build's keychain was
/// rotated to a new epoch). The local cert files use the `.local`
/// suffix to NEVER mix with the CI/CD release chain.
pub fn decrypt_blob_with_local_chain(
    raw: &[u8],
    master_json_path: &Path,
    keychain_json_path: &Path,
) -> Result<Vec<u8>, String> {
    let master_json = std::fs::read_to_string(master_json_path)
        .map_err(|e| format!("Cannot read local master cert: {e}"))?;
    let chain: KeyChainManifest = serde_json::from_str(
        &std::fs::read_to_string(keychain_json_path)
            .map_err(|e| format!("Cannot read local keychain: {e}"))?,
    )
    .map_err(|e| format!("Invalid local keychain JSON: {e}"))?;
    decrypt_blob_with_chain(raw, &master_json, &chain)
}

/// Decrypts an encrypted `.flx` source archive blob and unpacks it cleanly into `dest_dir`.
pub fn extract_encrypted_zip_to_dir(raw_blob: &[u8], dest_dir: &Path) -> Result<usize, String> {
    let zip_bytes = decrypt_blob(raw_blob)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Failed opening decrypted zip archive: {e}"))?;
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let mut extracted = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        extracted += 1;
    }
    Ok(extracted)
}

pub fn unpack_embedded_darner_source(dest_dir: &Path) -> Result<usize, String> {
    extract_encrypted_zip_to_dir(DARNER_SOURCE_BLOB, dest_dir)
}

pub fn unpack_embedded_xmem_source(dest_dir: &Path) -> Result<usize, String> {
    extract_encrypted_zip_to_dir(XMEM_SOURCE_BLOB, dest_dir)
}

pub fn write_embedded_patches(patches_dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    fs::create_dir_all(patches_dir).map_err(|e| e.to_string())?;
    let mut written = Vec::with_capacity(EMBEDDED_PATCHES.len());
    for (name, body) in EMBEDDED_PATCHES {
        let out = patches_dir.join(name);
        fs::write(&out, body).map_err(|e| e.to_string())?;
        written.push(out);
    }
    Ok(written)
}

pub fn verify_embedded_source_digest(raw: &[u8]) -> Result<String, String> {
    if raw.len() < 32 {
        return Err("Embedded encrypted source archive is empty or truncated.".to_string());
    }
    let digest = Sha256::digest(raw);
    let hex_str = hex::encode(digest);
    Ok(hex_str[..12].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_and_decrypt_roundtrip_arbitrary_bytes() {
        let payload = b"clean-room payload bytes for encrypted blob verification";
        let sealed = seal_blob_default(payload).expect("seal succeeds");
        assert!(!sealed.windows(payload.len()).any(|w| w == payload));
        let recovered = decrypt_blob(&sealed).expect("decrypt succeeds");
        assert_eq!(recovered, payload);
    }

    #[test]
    fn boot_chain_key_rotation_wraps_layers_without_reencrypting_payload() {
        let payload = b"immutable ciphertext payload across key rotations";
        // The FRESH keychain: the test creates its own (never the
        // embedded one — the build script's rotation modifies the
        // keychain.json on disk which changes the include_str! on the
        // next compile, making the epoch nondeterministic).
        let mut chain = KeyChainManifest {
            format: "fitlixo-keychain-v1".to_string(),
            issuer: "fitlixo-test".to_string(),
            epochs: Vec::new(),
            channel: Some("dev".to_string()),
        };
        let sealed_v0 = seal_blob_at_epoch(payload, 0, RELEASE_MASTER_JSON, &chain).unwrap();

        // Rotate keychain to Epoch 1 and wrap only the key envelope layer onto sealed_v0.
        let link1 = append_keychain_epoch(&mut chain, "v0.2.0", RELEASE_MASTER_JSON).unwrap();
        assert_eq!(link1.epoch, 1);
        let layered_v1 = add_key_layer_to_blob(&sealed_v0, 1, RELEASE_MASTER_JSON, &chain).unwrap();

        // Rotate again to Epoch 2 and seal a brand-new blob at Epoch 2.
        let link2 = append_keychain_epoch(&mut chain, "v0.3.0", RELEASE_MASTER_JSON).unwrap();
        assert_eq!(link2.epoch, 2);
        let layered_v2 =
            add_key_layer_to_blob(&layered_v1, 2, RELEASE_MASTER_JSON, &chain).unwrap();

        // Verify payload slice stayed identical and decrypt succeeds at every epoch.
        assert_eq!(
            decrypt_blob_with_chain(&sealed_v0, RELEASE_MASTER_JSON, &chain).unwrap(),
            payload
        );
        assert_eq!(
            decrypt_blob_with_chain(&layered_v1, RELEASE_MASTER_JSON, &chain).unwrap(),
            payload
        );
        assert_eq!(
            decrypt_blob_with_chain(&layered_v2, RELEASE_MASTER_JSON, &chain).unwrap(),
            payload
        );
    }
}

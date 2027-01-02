//! Cluster KEK file loading, Shamir threshold share splitting/reconstruction, and CSPRNG entropy.

use std::io::Write;

const MAX_KEK_FILE_BYTES: u64 = 128;
const MAX_KEK_SHARE_FILE_BYTES: u64 = 4_096;

/// Non-secret summary emitted after splitting a Cluster KEK into Shamir share files.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitKekSummary {
    pub schema: String,
    pub threshold_k: u8,
    pub total_n: u8,
    pub commitment_blake3: String,
    pub share_files: Vec<String>,
}

/// Generate fresh OS CSPRNG [`molten_vault_core::EnvelopeEntropy`] in the imperative shell.
///
/// # Errors
/// Returns [`molten_vault_core::SecretError::Crypto`] if OS randomness fails.
pub fn generate_envelope_entropy()
-> core::result::Result<molten_vault_core::EnvelopeEntropy, molten_vault_core::SecretError> {
    generate_envelope_entropy_with(&super::entropy::OsSecretRng)
}

/// Generate [`molten_vault_core::EnvelopeEntropy`] from an injected [`crate::VaultRng`] port.
///
/// # Errors
/// Returns [`molten_vault_core::SecretError::Crypto`] if the entropy source fails.
pub fn generate_envelope_entropy_with(
    rng: &dyn super::entropy::VaultRng,
) -> core::result::Result<molten_vault_core::EnvelopeEntropy, molten_vault_core::SecretError> {
    let mut dek = [0_u8; 32];
    let mut nonce = [0_u8; 12];
    let mut dek_nonce = [0_u8; 12];
    rng.fill_bytes(&mut dek)
        .map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random DEK"))?;
    rng.fill_bytes(&mut nonce)
        .map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random payload nonce"))?;
    rng.fill_bytes(&mut dek_nonce)
        .map_err(|_| molten_vault_core::SecretError::crypto("failed to generate random DEK wrap nonce"))?;
    Ok(molten_vault_core::EnvelopeEntropy { dek, nonce, dek_nonce })
}

/// Load a 32-byte raw or 64-char lowercase hex Cluster KEK from disk (refusing symlinks and
/// immutable store paths).
///
/// # Errors
/// Returns a diagnostic if the path is missing, a symlink, inside an immutable store, oversized,
/// or invalid.
pub fn load_kek_file(path: &std::path::Path) -> core::result::Result<molten_vault_core::ClusterKek, String> {
    super::files::reject_immutable_store_path(path, "vault KEK file")?;
    let mut raw = super::files::read_bounded_regular_file(path, MAX_KEK_FILE_BYTES)
        .map_err(|err| format!("cannot read vault KEK file: {err}"))?;
    let kek = molten_vault_core::ClusterKek::from_raw_or_hex(&raw)
        .map_err(|err| format!("invalid vault KEK file {}: {err}", path.display()));
    zeroize::Zeroize::zeroize(&mut raw);
    kek
}

/// Load and validate one JSON Shamir [`molten_vault_core::KekShare`] file from disk (refusing
/// symlinks, immutable store paths, and unknown fields).
///
/// # Errors
/// Returns a diagnostic if reading, parsing, or validating the share fails.
pub fn load_kek_share_file(path: &std::path::Path) -> core::result::Result<molten_vault_core::KekShare, String> {
    super::files::reject_immutable_store_path(path, "vault KEK share file")?;
    let mut raw = super::files::read_bounded_regular_file(path, MAX_KEK_SHARE_FILE_BYTES)
        .map_err(|err| format!("cannot read vault KEK share file: {err}"))?;
    let parsed: core::result::Result<molten_vault_core::KekShare, String> =
        serde_json::from_slice(&raw).map_err(|err| format!("invalid vault KEK share JSON {}: {err}", path.display()));
    zeroize::Zeroize::zeroize(&mut raw);
    let share = parsed?;
    share.validate().map_err(|err| format!("invalid vault KEK share {}: {err}", path.display()))?;
    Ok(share)
}

/// Load a `k`-of-`n` quorum of Shamir KEK share files and reconstruct the Cluster KEK strictly in
/// memory with cryptographic BLAKE3 commitment verification.
///
/// # Errors
/// Returns a diagnostic if any share file fails to load, quorum is unmet, indices duplicate, or
/// the BLAKE3 commitment check fails.
pub fn load_kek_from_shares(
    paths: &[std::path::PathBuf],
) -> core::result::Result<molten_vault_core::ClusterKek, String> {
    if paths.is_empty() {
        return Err(String::from("at least two KEK share files are required for threshold unseal"));
    }
    let mut shares = Vec::with_capacity(paths.len());
    for path in paths {
        shares.push(load_kek_share_file(path)?);
    }
    let result =
        molten_vault_core::combine_cluster_kek(&shares).map_err(|err| format!("threshold KEK unseal failed: {err}"));
    drop(shares);
    result
}

/// Split `kek` into `total_n` Shamir GF(256) shares with threshold `threshold_k` using fresh OS
/// CSPRNG entropy and write `share-1.json`..`share-<n>.json` with `0600` permissions inside
/// `out_dir`.
///
/// Refuses to overwrite existing share files and zeroizes all temporary entropy and serialized
/// share buffers immediately after writing.
///
/// # Errors
/// Returns a diagnostic if threshold parameters, OS randomness, directory checks, or file writes
/// fail.
pub fn write_kek_shares_dir(
    kek: &molten_vault_core::ClusterKek,
    scheme: molten_vault_core::SplitScheme,
    out_dir: &std::path::Path,
) -> core::result::Result<SplitKekSummary, String> {
    write_shares_dir_with(kek, scheme, out_dir, &super::entropy::OsSecretRng)
}

/// Split `kek` into `scheme.total_n` Shamir GF(256) shares using an injected [`crate::VaultRng`]
/// port and write `share-1.json`..`share-<n>.json` with `0600` permissions inside `out_dir`.
///
/// # Errors
/// Returns a diagnostic if threshold parameters, entropy generation, directory checks, or file
/// writes fail.
pub fn write_shares_dir_with(
    kek: &molten_vault_core::ClusterKek,
    scheme: molten_vault_core::SplitScheme,
    out_dir: &std::path::Path,
    rng: &dyn super::entropy::VaultRng,
) -> core::result::Result<SplitKekSummary, String> {
    let molten_vault_core::SplitScheme { threshold_k, total_n } = scheme;
    if threshold_k < molten_vault_core::MIN_THRESHOLD_K || total_n < threshold_k {
        return Err(format!(
            "invalid threshold parameters: require 2 <= threshold ({threshold_k}) <= shares ({total_n})"
        ));
    }
    super::files::reject_immutable_store_path(out_dir, "KEK share output directory")?;
    if let Ok(meta) = std::fs::symlink_metadata(out_dir) {
        if meta.file_type().is_symlink() {
            return Err(format!("output directory {} must not be a symlink", out_dir.display()));
        }
        if !meta.file_type().is_dir() {
            return Err(format!("output path {} must be a directory", out_dir.display()));
        }
    }
    let entropy_len_u64 = molten_vault_core::required_split_entropy_bytes(threshold_k)
        .map_err(|err| format!("invalid threshold: {err}"))?;
    let entropy_len =
        usize::try_from(entropy_len_u64).map_err(|_| String::from("entropy length exceeds platform address space"))?;
    let mut entropy = zeroize::Zeroizing::new(vec![0_u8; entropy_len]);
    rng.fill_bytes(&mut entropy)
        .map_err(|_| String::from("failed to generate CSPRNG entropy for KEK split"))?;

    let shares = molten_vault_core::split_kek(kek.as_bytes(), scheme, &entropy)
        .map_err(|err| format!("failed to split KEK: {err}"))?;
    drop(entropy);

    std::fs::create_dir_all(out_dir)
        .map_err(|err| format!("cannot create share output dir {}: {err}", out_dir.display()))?;

    let commitment_hex = shares
        .first()
        .map(molten_vault_core::KekShare::commitment_hex)
        .ok_or_else(|| String::from("split_kek produced zero shares"))?;

    let mut share_files = Vec::with_capacity(shares.len());
    for share in &shares {
        share_files.push(write_single_share(out_dir, share)?);
    }
    drop(shares);
    debug_assert_eq!(share_files.len(), usize::from(total_n));
    debug_assert!(!commitment_hex.is_empty());

    Ok(SplitKekSummary {
        schema: String::from(molten_vault_core::KEK_SHARE_SCHEMA),
        threshold_k,
        total_n,
        commitment_blake3: commitment_hex,
        share_files,
    })
}

fn write_single_share(
    out_dir: &std::path::Path,
    share: &molten_vault_core::KekShare,
) -> core::result::Result<String, String> {
    let path = out_dir.join(format!("share-{}.json", share.index));
    let mut encoded =
        serde_json::to_vec_pretty(share).map_err(|err| format!("cannot serialize share-{}: {err}", share.index))?;
    encoded.push(b'\n');

    let write_res = write_owner_only_new_file(&path, &encoded);
    zeroize::Zeroize::zeroize(&mut encoded);
    write_res?;
    Ok(path.display().to_string())
}

fn write_owner_only_new_file(path: &std::path::Path, bytes: &[u8]) -> core::result::Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|err| format!("cannot create share file {}: {err}", path.display()))?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _removed = std::fs::remove_file(path);
        return Err(format!("cannot write share file {}: {err}", path.display()));
    }
    Ok(())
}

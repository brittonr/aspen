//! Zero-Nix Mantle Fleet TCB source-binding admission (`molten-node-source-trust-v2-mantle`).
//!
//! Pure Rust, fail-closed, zero `nix` subprocesses, zero network access.

pub const MANTLE_TRUST_SCHEMA: &str = "molten-node-source-trust-v2-mantle";
pub const MANTLE_PRODUCER_PROFILE: &str = "mantle-zero-nix-fleet-tcb-v2";
pub const FLEET_TCB_PINS_SCHEMA: &str = "noble-fleet-tcb-npkg-v3-manifest/v1";
pub const FLEET_TCB_PINS_FILE: &str = "fleet-tcb-pins.json";
pub const FLEET_TCB_MIN_DUAL_ISA_KERNELS: u64 = 32;
const FLEET_TCB_PINS_MAX_BYTES: u64 = 1_048_576;
const MAX_HOST_BYTES: usize = 255;

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MantleTrust {
    pub schema: String,
    pub host: String,
    pub molten_bin_path: String,
    pub molten_bin_blake3: String,
    pub fleet_tcb_ca_dir: String,
    pub fleet_tcb_pins_blake3: String,
    pub ed25519_public_key: String,
    pub signature_hex: String,
}

#[derive(serde::Deserialize)]
struct FleetTcbPinsManifest {
    schema: String,
    total_dual_isa_kernels: u64,
}

pub(super) trait MantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir>;
    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash>;
}

pub(super) struct LiveMantleFs;

impl MantleFs for LiveMantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        open_regular_directory(path, "fleet_tcb_ca_dir")
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        measure_regular_binary_path(path)
    }
}

/// Canonical domain-separated signing payload for `molten-node-source-trust-v2-mantle`.
pub fn canonical_signing_message(
    host: &str,
    molten_bin_path: &str,
    molten_bin_blake3: &str,
    fleet_tcb_ca_dir: &str,
    fleet_tcb_pins_blake3: &str,
) -> String {
    format!(
        "{MANTLE_TRUST_SCHEMA}\0{host}\0{molten_bin_path}\0{molten_bin_blake3}\0{fleet_tcb_ca_dir}\0{fleet_tcb_pins_blake3}"
    )
}

/// Generates a fresh 32-byte Ed25519 signing seed from the OS CSPRNG.
pub fn generate_ed25519_seed() -> crate::failures::Result<[u8; 32]> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|error| super::invalid(format!("OS CSPRNG failure: {error}")))?;
    Ok(seed)
}

/// Generates an 8-byte OS CSPRNG nonce for atomic staging filenames.
pub fn random_staging_nonce() -> crate::failures::Result<[u8; 8]> {
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|error| super::invalid(format!("OS CSPRNG failure: {error}")))?;
    Ok(nonce)
}

/// Parses an Ed25519 32-byte signing seed from either 32 raw bytes or 64 ASCII hex characters.
pub fn parse_ed25519_seed(bytes: &[u8]) -> crate::failures::Result<[u8; 32]> {
    if bytes.len() == 32 {
        let mut seed = [0u8; 32];
        seed.copy_from_slice(bytes);
        return Ok(seed);
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| super::invalid("ed25519 signing key must be 32 raw bytes or 64 hex characters"))?;
    let trimmed = text.trim();
    if trimmed.len() != 64 {
        return Err(super::invalid("ed25519 signing key must be 32 raw bytes or 64 hex characters"));
    }
    let mut seed = [0u8; 32];
    hex::decode_to_slice(trimmed, &mut seed)
        .map_err(|_| super::invalid("ed25519 signing key hex encoding is invalid"))?;
    Ok(seed)
}

/// Validates `fleet-tcb-pins.json` bytes and returns their BLAKE3 hash.
pub fn validate_fleet_tcb_pins_bytes(bytes: &[u8]) -> crate::failures::Result<blake3::Hash> {
    if bytes.len() as u64 > FLEET_TCB_PINS_MAX_BYTES {
        return Err(super::invalid("fleet-tcb-pins.json exceeds 1 MiB bound"));
    }
    let manifest: FleetTcbPinsManifest = serde_json::from_slice(bytes)
        .map_err(|error| super::invalid(format!("fleet-tcb-pins.json parse failed: {error}")))?;
    if manifest.schema != FLEET_TCB_PINS_SCHEMA {
        return Err(super::invalid(format!(
            "unsupported fleet-tcb-pins.json schema: expected {FLEET_TCB_PINS_SCHEMA}"
        )));
    }
    if manifest.total_dual_isa_kernels < FLEET_TCB_MIN_DUAL_ISA_KERNELS {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {} is below minimum {FLEET_TCB_MIN_DUAL_ISA_KERNELS}",
            manifest.total_dual_isa_kernels
        )));
    }
    Ok(blake3::hash(bytes))
}

/// Signs precomputed digests into a canonical `molten-node-source-trust-v2-mantle` trust document.
pub fn seal_mantle_trust_from_digests(
    host: &str,
    molten_bin_path: &str,
    molten_bin_hash: blake3::Hash,
    fleet_tcb_ca_dir: &str,
    fleet_tcb_pins_hash: blake3::Hash,
    signing_key: &ed25519_dalek::SigningKey,
) -> crate::failures::Result<MantleTrust> {
    validate_host(host)?;
    validate_absolute_clean_path(molten_bin_path, "molten_bin_path")?;
    validate_absolute_clean_path(fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
    let molten_bin_blake3 = molten_bin_hash.to_hex().to_string();
    let fleet_tcb_pins_blake3 = fleet_tcb_pins_hash.to_hex().to_string();
    let ed25519_public_key = hex::encode(signing_key.verifying_key().to_bytes());
    let message =
        canonical_signing_message(host, molten_bin_path, &molten_bin_blake3, fleet_tcb_ca_dir, &fleet_tcb_pins_blake3);
    let signature = ed25519_dalek::Signer::sign(signing_key, message.as_bytes());
    let signature_hex = hex::encode(signature.to_bytes());
    Ok(MantleTrust {
        schema: MANTLE_TRUST_SCHEMA.to_owned(),
        host: host.to_owned(),
        molten_bin_path: molten_bin_path.to_owned(),
        molten_bin_blake3,
        fleet_tcb_ca_dir: fleet_tcb_ca_dir.to_owned(),
        fleet_tcb_pins_blake3,
        ed25519_public_key,
        signature_hex,
    })
}

/// Measures a binary and `<fleet_tcb_ca_dir>/fleet-tcb-pins.json` on disk and signs a `v2-mantle`
/// trust document.
pub fn seal_mantle_trust_paths(
    host: &str,
    molten_bin_path: &std::path::Path,
    fleet_tcb_ca_dir: &std::path::Path,
    signing_key: &ed25519_dalek::SigningKey,
) -> crate::failures::Result<MantleTrust> {
    let molten_bin_str =
        molten_bin_path.to_str().ok_or_else(|| super::invalid("molten_bin_path must be valid UTF-8"))?;
    let ca_dir_str = fleet_tcb_ca_dir.to_str().ok_or_else(|| super::invalid("fleet_tcb_ca_dir must be valid UTF-8"))?;
    validate_host(host)?;
    validate_absolute_clean_path(molten_bin_str, "molten_bin_path")?;
    validate_absolute_clean_path(ca_dir_str, "fleet_tcb_ca_dir")?;

    let molten_bin_hash = measure_regular_binary_path(molten_bin_path)?;
    let ca_dir = open_regular_directory(fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
    let pins_bytes = super::measure::read_regular_nofollow(&ca_dir, FLEET_TCB_PINS_FILE, FLEET_TCB_PINS_MAX_BYTES)?;
    let fleet_tcb_pins_hash = validate_fleet_tcb_pins_bytes(&pins_bytes)?;
    seal_mantle_trust_from_digests(host, molten_bin_str, molten_bin_hash, ca_dir_str, fleet_tcb_pins_hash, signing_key)
}

pub(super) fn admit_measured(
    trust_bytes: &[u8],
    measurement: super::Measurement,
) -> crate::failures::Result<super::Accepted> {
    admit_measured_with_fs(trust_bytes, measurement, &LiveMantleFs)
}

pub(super) fn admit_measured_with_fs(
    trust_bytes: &[u8],
    measurement: super::Measurement,
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::Accepted> {
    let trust: MantleTrust = serde_json::from_slice(trust_bytes)
        .map_err(|error| super::invalid(format!("mantle source trust parse failed: {error}")))?;
    if trust.schema != MANTLE_TRUST_SCHEMA {
        return Err(super::invalid("unsupported mantle source trust schema"));
    }
    validate_host(&trust.host)?;
    validate_store_path(&trust.molten_bin_path, "molten_bin_path")?;
    validate_store_path(&trust.fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;

    let expected_bin_bytes = decode_lower_hex::<32>(&trust.molten_bin_blake3, "molten_bin_blake3")?;
    let expected_pins_bytes = decode_lower_hex::<32>(&trust.fleet_tcb_pins_blake3, "fleet_tcb_pins_blake3")?;
    let public_key_bytes = decode_lower_hex::<32>(&trust.ed25519_public_key, "ed25519_public_key")?;
    let signature_bytes = decode_lower_hex::<64>(&trust.signature_hex, "signature_hex")?;

    let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(&public_key_bytes)
        .map_err(|_| super::invalid("mantle source trust has invalid ed25519_public_key"))?;
    let signature = ed25519_dalek::Signature::from_bytes(&signature_bytes);
    let message = canonical_signing_message(
        &trust.host,
        &trust.molten_bin_path,
        &trust.molten_bin_blake3,
        &trust.fleet_tcb_ca_dir,
        &trust.fleet_tcb_pins_blake3,
    );
    verifying_key
        .verify_strict(message.as_bytes(), &signature)
        .map_err(|_| super::invalid("mantle source trust Ed25519 signature verification failed"))?;

    let actual_bin_hash = match measurement {
        super::Measurement::CurrentProcess => super::measure::executing_hash()?,
        super::Measurement::SelectedOutput => {
            fs.measure_selected_binary(std::path::Path::new(&trust.molten_bin_path))?
        }
    };
    let expected_bin_hash = blake3::Hash::from_bytes(expected_bin_bytes);
    if actual_bin_hash != expected_bin_hash {
        return Err(super::invalid("mantle source trust binary BLAKE3 digest mismatch"));
    }
    let executing_ref = crate::codec::content_ref_from_blake3_hash(actual_bin_hash);

    let ca_dir = fs.open_ca_dir(std::path::Path::new(&trust.fleet_tcb_ca_dir))?;
    let pins_bytes = super::measure::read_regular_nofollow(&ca_dir, FLEET_TCB_PINS_FILE, FLEET_TCB_PINS_MAX_BYTES)?;
    let actual_pins_hash = validate_fleet_tcb_pins_bytes(&pins_bytes)?;
    let expected_pins_hash = blake3::Hash::from_bytes(expected_pins_bytes);
    if actual_pins_hash != expected_pins_hash {
        return Err(super::invalid("mantle source trust fleet-tcb-pins.json BLAKE3 digest mismatch"));
    }
    let pins_ref = crate::codec::content_ref_from_blake3_hash(actual_pins_hash);

    let binding_ref = crate::codec::content_ref_from_bytes(trust_bytes);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2", vec![
        crate::codec::string(MANTLE_TRUST_SCHEMA),
        crate::codec::string(MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&trust.host),
        crate::codec::string(&trust.molten_bin_path),
        crate::codec::string(&executing_ref),
        crate::codec::string(&trust.fleet_tcb_ca_dir),
        crate::codec::string(&pins_ref),
        crate::codec::string(&trust.ed25519_public_key),
    ]);
    let gate_ref = crate::codec::canonical_hash(&gate_value)?;
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(MANTLE_TRUST_SCHEMA),
        crate::codec::string(MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(&executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&pins_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}

fn validate_host(host: &str) -> crate::failures::Result<()> {
    if host.is_empty() || host.len() > MAX_HOST_BYTES || host.contains('\0') || host.trim() != host {
        return Err(super::invalid("mantle source trust host must be a non-empty bounded string without NUL bytes"));
    }
    Ok(())
}

fn validate_absolute_clean_path(raw: &str, field: &str) -> crate::failures::Result<()> {
    if raw.is_empty() || !raw.starts_with('/') || raw.contains('\0') || raw.ends_with('/') {
        return Err(super::invalid(format!("mantle source trust {field} must be a canonical absolute path")));
    }
    for segment in raw.split('/').skip(1) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(super::invalid(format!("mantle source trust {field} must not contain path traversal")));
        }
    }
    Ok(())
}

fn validate_store_path(raw: &str, field: &str) -> crate::failures::Result<()> {
    validate_absolute_clean_path(raw, field)?;
    if !raw.starts_with("/nix/store/") && !raw.starts_with("/mantle/store/") {
        return Err(super::invalid(format!("mantle source trust {field} must be under /nix/store/ or /mantle/store/")));
    }
    let segments = raw.split('/').skip(1).count();
    if segments < 3 {
        return Err(super::invalid(format!("mantle source trust {field} must name a store entry")));
    }
    Ok(())
}

fn decode_lower_hex<const N: usize>(value: &str, field: &str) -> crate::failures::Result<[u8; N]> {
    if value.len() != N * 2 || !value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(super::invalid(format!("mantle source trust {field} must be {} lowercase hex characters", N * 2)));
    }
    let mut out = [0u8; N];
    hex::decode_to_slice(value, &mut out)
        .map_err(|error| super::invalid(format!("mantle source trust {field} hex decode failed: {error}")))?;
    Ok(out)
}

fn open_regular_directory(path: &std::path::Path, field: &str) -> crate::failures::Result<cap_std::fs::Dir> {
    let metadata = std::fs::symlink_metadata(path).map_err(crate::failures::Failure::from)?;
    if !metadata.is_dir() {
        return Err(super::invalid(format!("mantle source trust {field} must be a regular directory")));
    }
    cap_std::fs::Dir::open_ambient_dir(path, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
}

fn measure_regular_binary_path(path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
    use cap_fs_ext::OpenOptionsFollowExt;

    let parent = path
        .parent()
        .ok_or_else(|| super::invalid("mantle source trust molten_bin_path has no parent directory"))?;
    let leaf = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| super::invalid("mantle source trust molten_bin_path has no UTF-8 file name"))?;
    let dir = open_regular_directory(parent, "molten_bin_path parent")?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = dir.open_with(leaf, &options).map_err(crate::failures::Failure::from)?;
    super::measure::hash_regular_file(file.into_std(), super::measure::MAX_EXECUTABLE_BYTES)
}

//! Zero-Nix Mantle Fleet TCB source-binding admission (`molten-node-source-trust-v2-mantle`).
//!
//! Pure Rust, fail-closed, zero `nix` subprocesses, zero network access.
//!
//! Security model and explicit non-claims:
//! - Operator Ed25519 public keys MUST be pinned outside the mutable `source-gate-trust.json`
//!   (explicit allowlist, `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`, or
//!   `/etc/molten/trusted-source-gate-pubkeys.json`). Self-signed unpinned keys fail closed.
//! - Every pinned `.npkg` bundle listed in `fleet-tcb-pins.json` is opened via `O_NOFOLLOW` inside
//!   `fleet_tcb_ca_dir`, verified against its pinned BLAKE3 digest, and structurally validated
//!   against the real 576-byte `.npkg v3` container layout (`NPKG\x03\x00\x00\x00`, version `3`,
//!   `ext_hdr_blake3`, `header_blake3`, `NPTB\x01\x00\x00\x00` proof table + `proof_table_blake3`,
//!   and every 256-byte entry's non-overlapping `NLD1` v1 proof blob + `proof_blake3`).
//! - Honest non-claims: `nld1_cic_replayed: false`, `lms_signature_verified: false` (this gate
//!   performs operator-pinned Ed25519 + BLAKE3 + structural `.npkg v3` admission, not Lean CIC
//!   proof replay or LMS signature verification).

pub const MANTLE_TRUST_SCHEMA: &str = "molten-node-source-trust-v2-mantle";
pub const MANTLE_PRODUCER_PROFILE: &str = "mantle-zero-nix-fleet-tcb-v2";
pub const FLEET_TCB_PINS_SCHEMA: &str = "noble-fleet-tcb-npkg-v3-manifest/v1";
pub const FLEET_TCB_PINS_FILE: &str = "fleet-tcb-pins.json";
pub const FLEET_TCB_MIN_DUAL_ISA_KERNELS: u64 = 32;
pub const TRUSTED_SOURCE_GATE_PUBKEYS_ENV: &str = "MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS";
pub const DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE: &str = "/etc/molten/trusted-source-gate-pubkeys.json";
pub const TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA: &str = "molten-trusted-source-gate-pubkeys-v1";
pub const DEV_CI_LMS_PUBKEY_BLAKE3_HEX: &str = "68b037bd70adb2f75b65676800f5b6b3623852fc8398415276368cce70f54ad8";

pub const NPKG_V3_HEADER_SIZE: usize = 576;
pub const NPKG_V3_MAGIC: &[u8; 8] = b"NPKG\x03\x00\x00\x00";
pub const NPKG_VERSION_V3: u32 = 3;
pub const NPKG_FLAG_HAS_PROOF_TABLE: u32 = 1 << 6;
pub const NPKG_V3_VERIFICATION_DEPTH: u32 = 3;
pub const NPKG_V3_EXT_HDR_DOMAIN: &[u8] = b"noble-npkg-v3-ext-hdr/v1\0";
pub const NPTB_V1_MAGIC: &[u8; 8] = b"NPTB\x01\x00\x00\x00";
pub const NPTB_HEADER_SIZE: usize = 16;
pub const NPTB_ENTRY_SIZE: usize = 256;
pub const NPTB_MAX_ENTRIES: u32 = 4096;
pub const NLD1_MAGIC: &[u8; 4] = b"NLD1";
pub const NLD1_VERSION_V1: u16 = 1;
pub const NLD1_HEADER_PREFIX_BYTES: usize = 64;
pub const NLD1_HEADER_SIZE: usize = 96;
pub const NLD1_MIN_LEN: u64 = 96;
pub const NLD1_DIGEST_DOMAIN: &[u8] = b"noble-lean-delta-export/v1\0";

const FLEET_TCB_PINS_MAX_BYTES: u64 = 1_048_576;
const FLEET_TCB_NPKG_MAX_BYTES: u64 = 128 * 1024 * 1024;
const FLEET_TCB_TOTAL_NPKG_MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FLEET_TCB_BUNDLES: usize = 256;
const TRUSTED_PUBKEYS_MAX_BYTES: u64 = 65_536;
const MAX_TRUSTED_PUBKEYS: usize = 64;
const MAX_HOST_BYTES: usize = 255;
const MAX_BUNDLE_FILENAME_BYTES: usize = 255;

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

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FleetTcbBundlePin {
    #[serde(alias = "file", alias = "path", alias = "bundle")]
    pub filename: String,
    #[serde(alias = "npkg_blake3", alias = "artifact_blake3")]
    pub blake3: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lms_pubkey_blake3: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FleetTcbPinsManifest {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_dual_isa_kernels: Option<u64>,
    pub bundles: Vec<FleetTcbBundlePin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lms_pubkey_blake3: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSourceGatePubkeysFile {
    pub schema: String,
    pub ed25519_public_keys: Vec<String>,
}

/// Structural verification result for a single `.npkg v3` bundle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpkgV3Verification {
    pub blake3: blake3::Hash,
    pub size_bytes: u64,
    pub nld1_entry_count: usize,
}

/// Explicit honest non-claims recorded in every Mantle source-gate admission receipt.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct MantleAdmissionNonClaims {
    pub nld1_cic_replayed: bool,
    pub lms_signature_verified: bool,
}

impl MantleAdmissionNonClaims {
    pub const STRUCTURAL_AND_BLAKE3_ONLY: Self = Self {
        nld1_cic_replayed: false,
        lms_signature_verified: false,
    };
}

struct NpkgV3ExtHeader {
    proof_table_offset: u64,
    proof_table_len: u64,
    proof_entry_count: u32,
    proof_table_blake3: [u8; 32],
}

struct VerifiedFleetTcbBundle {
    filename: String,
    blake3_ref: String,
    size_bytes: u64,
    nld1_entry_count: usize,
}

struct VerifiedFleetTcbCaDir {
    pins_hash: blake3::Hash,
    verified_bundles: Vec<VerifiedFleetTcbBundle>,
    non_claims: MantleAdmissionNonClaims,
}

struct ParsedMantleTrust {
    trust: MantleTrust,
    expected_bin_hash: blake3::Hash,
    expected_pins_hash: blake3::Hash,
    signature: ed25519_dalek::Signature,
}

struct PinnedEd25519Allowlist {
    keys: std::collections::BTreeMap<String, ed25519_dalek::VerifyingKey>,
}

impl PinnedEd25519Allowlist {
    fn from_hex_keys(keys: &[String]) -> crate::failures::Result<Self> {
        if keys.is_empty() {
            return Err(super::invalid("mantle source trust requires a non-empty pinned ed25519 public-key allowlist"));
        }
        if keys.len() > MAX_TRUSTED_PUBKEYS {
            return Err(super::invalid(format!(
                "mantle source trust pinned allowlist exceeds maximum of {MAX_TRUSTED_PUBKEYS} keys"
            )));
        }
        let mut map = std::collections::BTreeMap::new();
        for key_hex in keys {
            let verifying_key = decode_ed25519_verifying_key(key_hex, "trusted_ed25519_public_keys")?;
            if map.insert(key_hex.clone(), verifying_key).is_some() {
                return Err(super::invalid(format!(
                    "mantle source trust pinned allowlist contains duplicate key {key_hex}"
                )));
            }
        }
        Ok(Self { keys: map })
    }

    fn lookup(&self, key_hex: &str) -> crate::failures::Result<&ed25519_dalek::VerifyingKey> {
        self.keys.get(key_hex).ok_or_else(|| {
            super::invalid(
                "mantle source trust ed25519_public_key is not in pinned operator allowlist (self-signed or untrusted key rejected)",
            )
        })
    }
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

/// Parses a comma-separated operator Ed25519 public-key allowlist from
/// `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`.
pub fn parse_trusted_ed25519_public_keys_env(raw: &str) -> crate::failures::Result<Vec<String>> {
    if !u64::try_from(raw.len()).is_ok_and(|len| len <= TRUSTED_PUBKEYS_MAX_BYTES) {
        return Err(super::invalid(format!("{TRUSTED_SOURCE_GATE_PUBKEYS_ENV} exceeds 64 KiB bound")));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(super::invalid(format!(
            "{TRUSTED_SOURCE_GATE_PUBKEYS_ENV} must list at least one 64-hex Ed25519 public key"
        )));
    }
    let mut keys = Vec::with_capacity(MAX_TRUSTED_PUBKEYS);
    for segment in trimmed.split(',') {
        if keys.len() >= MAX_TRUSTED_PUBKEYS {
            return Err(super::invalid(format!(
                "{TRUSTED_SOURCE_GATE_PUBKEYS_ENV} exceeds maximum of {MAX_TRUSTED_PUBKEYS} keys"
            )));
        }
        let candidate = segment.trim();
        if candidate.is_empty() {
            return Err(super::invalid(format!("{TRUSTED_SOURCE_GATE_PUBKEYS_ENV} contains an empty key entry")));
        }
        keys.push(candidate.to_owned());
    }
    let _allowlist = PinnedEd25519Allowlist::from_hex_keys(&keys)?;
    Ok(keys)
}

/// Parses a pinned operator Ed25519 public-key allowlist JSON file
/// (`molten-trusted-source-gate-pubkeys-v1`).
pub fn parse_trusted_ed25519_public_keys_json(bytes: &[u8]) -> crate::failures::Result<Vec<String>> {
    if !u64::try_from(bytes.len()).is_ok_and(|len| len <= TRUSTED_PUBKEYS_MAX_BYTES) {
        return Err(super::invalid("trusted source-gate pubkeys file exceeds 64 KiB bound"));
    }
    let parsed: TrustedSourceGatePubkeysFile = serde_json::from_slice(bytes)
        .map_err(|error| super::invalid(format!("trusted source-gate pubkeys parse failed: {error}")))?;
    if parsed.schema != TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA {
        return Err(super::invalid(format!(
            "unsupported trusted source-gate pubkeys schema: expected {TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA}"
        )));
    }
    let _allowlist = PinnedEd25519Allowlist::from_hex_keys(&parsed.ed25519_public_keys)?;
    Ok(parsed.ed25519_public_keys)
}

/// Loads a pinned operator Ed25519 public-key allowlist from an absolute, traversal-free,
/// non-symlink regular file on disk (`O_NOFOLLOW`).
pub fn load_trusted_ed25519_public_keys_from_file(path: &std::path::Path) -> crate::failures::Result<Vec<String>> {
    validate_clean_absolute_file_path(path, "trusted_source_gate_pubkeys_file")?;
    let parent = path
        .parent()
        .ok_or_else(|| super::invalid("trusted_source_gate_pubkeys_file has no parent directory"))?;
    let leaf = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| super::invalid("trusted_source_gate_pubkeys_file has no UTF-8 file name"))?;
    let dir = open_regular_directory(parent, "trusted_source_gate_pubkeys_file parent").map_err(|error| {
        super::invalid(format!(
            "failed to open pinned operator trust roots directory for {} (or set {TRUSTED_SOURCE_GATE_PUBKEYS_ENV}): {error}",
            path.display()
        ))
    })?;
    let bytes = super::measure::read_regular_nofollow(&dir, leaf, TRUSTED_PUBKEYS_MAX_BYTES).map_err(|error| {
        super::invalid(format!(
            "failed to read pinned operator trust roots at {} (or set {TRUSTED_SOURCE_GATE_PUBKEYS_ENV}): {error}",
            path.display()
        ))
    })?;
    parse_trusted_ed25519_public_keys_json(&bytes)
}

/// Loads the operator-pinned Ed25519 public-key allowlist from `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`
/// or `/etc/molten/trusted-source-gate-pubkeys.json`, failing closed if unconfigured or empty.
pub fn load_operator_trusted_ed25519_public_keys() -> crate::failures::Result<Vec<String>> {
    load_operator_trusted_ed25519_public_keys_from(
        std::env::var_os(TRUSTED_SOURCE_GATE_PUBKEYS_ENV),
        std::path::Path::new(DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE),
    )
}

pub(super) fn load_operator_trusted_ed25519_public_keys_from(
    env_value: Option<std::ffi::OsString>,
    default_file: &std::path::Path,
) -> crate::failures::Result<Vec<String>> {
    if let Some(raw_os) = env_value {
        let raw = raw_os
            .into_string()
            .map_err(|_| super::invalid(format!("{TRUSTED_SOURCE_GATE_PUBKEYS_ENV} must be valid UTF-8")))?;
        return parse_trusted_ed25519_public_keys_env(&raw);
    }
    load_trusted_ed25519_public_keys_from_file(default_file)
}

/// Validates `fleet-tcb-pins.json` bytes (schema, optional kernel count floor, non-empty unique
/// `bundles`, traversal-free `.npkg` filenames, 64-lowercase-hex BLAKE3 digests, and non-dev
/// `lms_pubkey_blake3` if present) and returns their BLAKE3 hash.
pub fn validate_fleet_tcb_pins_bytes(bytes: &[u8]) -> crate::failures::Result<blake3::Hash> {
    parse_and_validate_fleet_tcb_pins_bytes(bytes).map(|(hash, _)| hash)
}

/// Validates the real 576-byte `.npkg v3` binary container layout matching `noble-pack/src/v3.rs`:
/// - `bytes.len() >= 576`, `bytes[0..8] == b"NPKG\x03\x00\x00\x00"`, `version` at `8..12 == 3`,
///   `flags` at `12..16` has `NPKG_FLAG_HAS_PROOF_TABLE` (`1 << 6`) set
/// - `total_file_len` at `240..248 == bytes.len()`, reserved `bytes[248..256] == 0`
/// - `ext_hdr_blake3` at `448..480 == blake3(b"noble-npkg-v3-ext-hdr/v1\0" || &bytes[512..576])`
/// - `header_blake3` at `480..512 == blake3(&bytes[0..480])`
/// - Extended header `[512..576]`: aligned `proof_table_offset` (at least 576), in-bounds
///   `proof_table_len` (at least 16), `proof_entry_count` in `1..=4096`, `proof_entry_size == 256`,
///   `verification_depth == 3`, `ext_reserved == 0`, `proof_table_blake3 == blake3(nptb_slice)`
/// - `NPTB\x01\x00\x00\x00` proof table + every 256-byte entry (`nld1_b3` at `[128..160]`,
///   `proof_table`-relative aligned `nld1_off` at `[160..168]`, `nld1_len` at `[168..176]`,
///   `verification_depth == 3` at `[184..188]`, `entry_reserved == 0` at `[188..192]`) referencing
///   non-overlapping `NLD1` v1 (`flags == 0`, `delta_decl_count >= 1`, internal
///   `noble-lean-delta-export/v1\0` digest verified) blobs inside `proof_table_slice`.
///
/// Honest non-claim: this validates BLAKE3 + `.npkg v3` container/proof-table integrity only; it
/// does NOT replay Lean CIC proof terms or verify LMS signatures.
pub fn validate_npkg_v3_bytes(bytes: &[u8]) -> crate::failures::Result<NpkgV3Verification> {
    if bytes.len() < NPKG_V3_HEADER_SIZE {
        return Err(super::invalid(format!(
            "npkg v3 bundle is truncated: {} bytes is below required {NPKG_V3_HEADER_SIZE}-byte header",
            bytes.len()
        )));
    }
    let total_file_len_actual =
        u64::try_from(bytes.len()).map_err(|_| super::invalid("npkg v3 bundle size overflow"))?;
    if bytes.get(0..8) != Some(NPKG_V3_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 bundle missing NPKG\\x03\\x00\\x00\\x00 header magic"));
    }
    let version = read_u32_le(bytes, 8, "npkg v3 version")?;
    if version != NPKG_VERSION_V3 {
        return Err(super::invalid(format!("unsupported npkg bundle version {version}: expected {NPKG_VERSION_V3}")));
    }
    let flags = read_u32_le(bytes, 12, "npkg v3 flags")?;
    if (flags & NPKG_FLAG_HAS_PROOF_TABLE) == 0 {
        return Err(super::invalid("npkg v3 flags missing NPKG_FLAG_HAS_PROOF_TABLE (1 << 6)"));
    }
    let declared_file_len = read_u64_le(bytes, 240, "npkg v3 total_file_len")?;
    if declared_file_len != total_file_len_actual {
        return Err(super::invalid(format!(
            "npkg v3 total_file_len mismatch: header declares {declared_file_len}, actual {total_file_len_actual}"
        )));
    }
    let header_reserved = read_u64_le(bytes, 248, "npkg v3 reserved")?;
    if header_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 reserved field [248..256] must be 0, got {header_reserved}")));
    }
    let ext_hdr_slice = bytes
        .get(512..NPKG_V3_HEADER_SIZE)
        .ok_or_else(|| super::invalid("npkg v3 bundle truncated at extended header"))?;
    let expected_ext_hdr_blake3 = read_bytes32(bytes, 448, "npkg v3 ext_hdr_blake3")?;
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(ext_hdr_slice);
    if *ext_hasher.finalize().as_bytes() != expected_ext_hdr_blake3 {
        return Err(super::invalid("npkg v3 ext_hdr_blake3 digest mismatch"));
    }
    let base_hdr_prefix = bytes.get(0..480).ok_or_else(|| super::invalid("npkg v3 bundle truncated at base header"))?;
    let expected_header_blake3 = read_bytes32(bytes, 480, "npkg v3 header_blake3")?;
    if *blake3::hash(base_hdr_prefix).as_bytes() != expected_header_blake3 {
        return Err(super::invalid("npkg v3 header_blake3 digest mismatch"));
    }

    let ext = parse_npkg_v3_ext_header(bytes, total_file_len_actual)?;
    let nld1_entry_count = validate_nptb_and_nld1_entries(bytes, &ext)?;
    Ok(NpkgV3Verification {
        blake3: blake3::hash(bytes),
        size_bytes: total_file_len_actual,
        nld1_entry_count,
    })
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

/// Measures a binary, `<fleet_tcb_ca_dir>/fleet-tcb-pins.json`, and every pinned `.npkg v3` bundle
/// on disk and signs a `v2-mantle` trust document.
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
    let verified_ca = verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    seal_mantle_trust_from_digests(
        host,
        molten_bin_str,
        molten_bin_hash,
        ca_dir_str,
        verified_ca.pins_hash,
        signing_key,
    )
}

pub(super) fn admit_measured(
    trust_bytes: &[u8],
    measurement: super::Measurement,
) -> crate::failures::Result<super::Accepted> {
    let _parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let trusted_pubkeys = load_operator_trusted_ed25519_public_keys()?;
    admit_measured_with_fs(trust_bytes, measurement, &trusted_pubkeys, &LiveMantleFs)
}

pub(super) fn admit_measured_with_fs(
    trust_bytes: &[u8],
    measurement: super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::Accepted> {
    let parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let allowlist = PinnedEd25519Allowlist::from_hex_keys(trusted_ed25519_public_keys)?;
    let pinned_verifying_key = allowlist.lookup(&parsed.trust.ed25519_public_key)?;
    let message = canonical_signing_message(
        &parsed.trust.host,
        &parsed.trust.molten_bin_path,
        &parsed.trust.molten_bin_blake3,
        &parsed.trust.fleet_tcb_ca_dir,
        &parsed.trust.fleet_tcb_pins_blake3,
    );
    pinned_verifying_key
        .verify_strict(message.as_bytes(), &parsed.signature)
        .map_err(|_| super::invalid("mantle source trust Ed25519 signature verification failed"))?;

    let actual_bin_hash = match measurement {
        super::Measurement::CurrentProcess => super::measure::executing_hash()?,
        super::Measurement::SelectedOutput => {
            fs.measure_selected_binary(std::path::Path::new(&parsed.trust.molten_bin_path))?
        }
    };
    if actual_bin_hash != parsed.expected_bin_hash {
        return Err(super::invalid("mantle source trust binary BLAKE3 digest mismatch"));
    }
    let executing_ref = crate::codec::content_ref_from_blake3_hash(actual_bin_hash);

    let ca_dir = fs.open_ca_dir(std::path::Path::new(&parsed.trust.fleet_tcb_ca_dir))?;
    let pins_bytes = super::measure::read_regular_nofollow(&ca_dir, FLEET_TCB_PINS_FILE, FLEET_TCB_PINS_MAX_BYTES)?;
    let actual_pins_hash = blake3::hash(&pins_bytes);
    if actual_pins_hash != parsed.expected_pins_hash {
        return Err(super::invalid("mantle source trust fleet-tcb-pins.json BLAKE3 digest mismatch"));
    }
    let verified_ca = verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    build_accepted_evidence(trust_bytes, &parsed.trust, &executing_ref, &verified_ca)
}

fn parse_and_validate_mantle_trust(trust_bytes: &[u8]) -> crate::failures::Result<ParsedMantleTrust> {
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
    let _parsed_key = decode_ed25519_verifying_key(&trust.ed25519_public_key, "ed25519_public_key")?;
    let signature_bytes = decode_lower_hex::<64>(&trust.signature_hex, "signature_hex")?;

    Ok(ParsedMantleTrust {
        trust,
        expected_bin_hash: blake3::Hash::from_bytes(expected_bin_bytes),
        expected_pins_hash: blake3::Hash::from_bytes(expected_pins_bytes),
        signature: ed25519_dalek::Signature::from_bytes(&signature_bytes),
    })
}

fn build_accepted_evidence(
    trust_bytes: &[u8],
    trust: &MantleTrust,
    executing_ref: &str,
    verified_ca: &VerifiedFleetTcbCaDir,
) -> crate::failures::Result<super::Accepted> {
    let pins_ref = crate::codec::content_ref_from_blake3_hash(verified_ca.pins_hash);
    let binding_ref = crate::codec::content_ref_from_bytes(trust_bytes);
    let mut bundle_records = Vec::with_capacity(verified_ca.verified_bundles.len());
    for bundle in &verified_ca.verified_bundles {
        let nld1_count_u64 =
            u64::try_from(bundle.nld1_entry_count).map_err(|_| super::invalid("npkg nld1 count overflow"))?;
        bundle_records.push(crate::codec::record("fleet-tcb-npkg-v3-bundle", vec![
            crate::codec::string(&bundle.filename),
            crate::codec::string(&bundle.blake3_ref),
            crate::codec::u64_value(bundle.size_bytes),
            crate::codec::u64_value(nld1_count_u64),
        ]));
    }
    let non_claims_record = crate::codec::record("mantle-source-gate-non-claims-v1", vec![
        crate::codec::record("nld1_cic_replayed", vec![crate::codec::bool_value(
            verified_ca.non_claims.nld1_cic_replayed,
        )]),
        crate::codec::record("lms_signature_verified", vec![crate::codec::bool_value(
            verified_ca.non_claims.lms_signature_verified,
        )]),
    ]);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2", vec![
        crate::codec::string(MANTLE_TRUST_SCHEMA),
        crate::codec::string(MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&trust.host),
        crate::codec::string(&trust.molten_bin_path),
        crate::codec::string(executing_ref),
        crate::codec::string(&trust.fleet_tcb_ca_dir),
        crate::codec::string(&pins_ref),
        crate::codec::string(&trust.ed25519_public_key),
        crate::codec::sequence(bundle_records),
        non_claims_record,
    ]);
    let gate_ref = crate::codec::canonical_hash(&gate_value)?;
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(MANTLE_TRUST_SCHEMA),
        crate::codec::string(MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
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

fn parse_and_validate_fleet_tcb_pins_bytes(
    bytes: &[u8],
) -> crate::failures::Result<(blake3::Hash, FleetTcbPinsManifest)> {
    if !u64::try_from(bytes.len()).is_ok_and(|len| len <= FLEET_TCB_PINS_MAX_BYTES) {
        return Err(super::invalid("fleet-tcb-pins.json exceeds 1 MiB bound"));
    }
    let manifest: FleetTcbPinsManifest = serde_json::from_slice(bytes)
        .map_err(|error| super::invalid(format!("fleet-tcb-pins.json parse failed: {error}")))?;
    if manifest.schema != FLEET_TCB_PINS_SCHEMA {
        return Err(super::invalid(format!(
            "unsupported fleet-tcb-pins.json schema: expected {FLEET_TCB_PINS_SCHEMA}"
        )));
    }
    if let Some(total_dual_isa_kernels) = manifest.total_dual_isa_kernels
        && total_dual_isa_kernels < FLEET_TCB_MIN_DUAL_ISA_KERNELS
    {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {total_dual_isa_kernels} is below minimum {FLEET_TCB_MIN_DUAL_ISA_KERNELS}"
        )));
    }
    if let Some(lms_pubkey) = manifest.lms_pubkey_blake3.as_deref() {
        validate_non_dev_lms_pubkey_blake3(lms_pubkey, "fleet-tcb-pins.json lms_pubkey_blake3")?;
    }
    if manifest.bundles.is_empty() {
        return Err(super::invalid("fleet-tcb-pins.json bundles list must be non-empty"));
    }
    if manifest.bundles.len() > MAX_FLEET_TCB_BUNDLES {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json bundle count {} exceeds maximum {MAX_FLEET_TCB_BUNDLES}",
            manifest.bundles.len()
        )));
    }
    let mut seen_filenames = std::collections::BTreeSet::new();
    for bundle in &manifest.bundles {
        validate_bundle_filename(&bundle.filename)?;
        if !seen_filenames.insert(bundle.filename.as_str()) {
            return Err(super::invalid(format!(
                "fleet-tcb-pins.json contains duplicate bundle filename {}",
                bundle.filename
            )));
        }
        let _expected = decode_lower_hex::<32>(&bundle.blake3, "bundle blake3")?;
        if let Some(lms_pubkey) = bundle.lms_pubkey_blake3.as_deref() {
            validate_non_dev_lms_pubkey_blake3(lms_pubkey, "bundle lms_pubkey_blake3")?;
        }
    }
    Ok((blake3::hash(bytes), manifest))
}

fn verify_fleet_tcb_ca_dir(
    ca_dir: &cap_std::fs::Dir,
    pins_bytes: &[u8],
) -> crate::failures::Result<VerifiedFleetTcbCaDir> {
    let (pins_hash, manifest) = parse_and_validate_fleet_tcb_pins_bytes(pins_bytes)?;
    let mut total_bytes: u64 = 0;
    let mut derived_dual_isa_kernels: u64 = 0;
    let mut verified_bundles = Vec::with_capacity(manifest.bundles.len());
    for bundle in &manifest.bundles {
        let expected_bytes = decode_lower_hex::<32>(&bundle.blake3, "bundle blake3")?;
        let expected_hash = blake3::Hash::from_bytes(expected_bytes);
        let npkg_bytes = super::measure::read_regular_nofollow(ca_dir, &bundle.filename, FLEET_TCB_NPKG_MAX_BYTES)
            .map_err(|error| {
                super::invalid(format!("fleet-tcb-pins.json bundle {} read failed: {error}", bundle.filename))
            })?;
        let bundle_len =
            u64::try_from(npkg_bytes.len()).map_err(|_| super::invalid("fleet-tcb-pins.json bundle size overflow"))?;
        total_bytes = total_bytes
            .checked_add(bundle_len)
            .ok_or_else(|| super::invalid("fleet-tcb-pins.json total bundle size overflow"))?;
        if total_bytes > FLEET_TCB_TOTAL_NPKG_MAX_BYTES {
            return Err(super::invalid("fleet-tcb-pins.json total bundle bytes exceed 512 MiB bound"));
        }
        let actual_hash = blake3::hash(&npkg_bytes);
        if actual_hash != expected_hash {
            return Err(super::invalid(format!(
                "mantle source trust npkg bundle {} BLAKE3 digest mismatch",
                bundle.filename
            )));
        }
        let verification = validate_npkg_v3_bytes(&npkg_bytes).map_err(|error| {
            super::invalid(format!("mantle source trust npkg bundle {} invalid: {error}", bundle.filename))
        })?;
        let bundle_dual_isa = u64::try_from(verification.nld1_entry_count / 2)
            .map_err(|_| super::invalid("fleet-tcb-pins.json derived dual-ISA kernel count overflow"))?;
        derived_dual_isa_kernels = derived_dual_isa_kernels
            .checked_add(bundle_dual_isa)
            .ok_or_else(|| super::invalid("fleet-tcb-pins.json derived dual-ISA kernel count overflow"))?;
        verified_bundles.push(VerifiedFleetTcbBundle {
            filename: bundle.filename.clone(),
            blake3_ref: crate::codec::content_ref_from_blake3_hash(verification.blake3),
            size_bytes: verification.size_bytes,
            nld1_entry_count: verification.nld1_entry_count,
        });
    }
    let effective_dual_isa_kernels = manifest.total_dual_isa_kernels.unwrap_or(derived_dual_isa_kernels);
    if effective_dual_isa_kernels < FLEET_TCB_MIN_DUAL_ISA_KERNELS {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {effective_dual_isa_kernels} is below minimum {FLEET_TCB_MIN_DUAL_ISA_KERNELS}"
        )));
    }
    Ok(VerifiedFleetTcbCaDir {
        pins_hash,
        verified_bundles,
        non_claims: MantleAdmissionNonClaims::STRUCTURAL_AND_BLAKE3_ONLY,
    })
}

fn parse_npkg_v3_ext_header(bytes: &[u8], total_file_len: u64) -> crate::failures::Result<NpkgV3ExtHeader> {
    let proof_table_offset = read_u64_le(bytes, 512, "npkg v3 proof_table_offset")?;
    let header_size_u64 = u64::try_from(NPKG_V3_HEADER_SIZE).map_err(|_| super::invalid("header size overflow"))?;
    if proof_table_offset < header_size_u64 || !proof_table_offset.is_multiple_of(8) {
        return Err(super::invalid(format!(
            "npkg v3 proof_table_offset {proof_table_offset} must be >= {NPKG_V3_HEADER_SIZE} and 8-byte aligned"
        )));
    }
    let proof_table_len = read_u64_le(bytes, 520, "npkg v3 proof_table_len")?;
    let nptb_header_u64 = u64::try_from(NPTB_HEADER_SIZE).map_err(|_| super::invalid("nptb header size overflow"))?;
    if proof_table_len < nptb_header_u64 {
        return Err(super::invalid(format!(
            "npkg v3 proof_table_len {proof_table_len} is below minimum {NPTB_HEADER_SIZE}"
        )));
    }
    let proof_table_end = proof_table_offset
        .checked_add(proof_table_len)
        .ok_or_else(|| super::invalid("npkg v3 proof_table range overflow"))?;
    if proof_table_end > total_file_len {
        return Err(super::invalid("npkg v3 proof_table extends past end of file"));
    }
    let proof_entry_count = read_u32_le(bytes, 528, "npkg v3 proof_entry_count")?;
    if !(1..=NPTB_MAX_ENTRIES).contains(&proof_entry_count) {
        return Err(super::invalid(format!(
            "npkg v3 proof_entry_count {proof_entry_count} must be in 1..={NPTB_MAX_ENTRIES}"
        )));
    }
    let proof_entry_size = read_u32_le(bytes, 532, "npkg v3 proof_entry_size")?;
    let expected_entry_size = u32::try_from(NPTB_ENTRY_SIZE).map_err(|_| super::invalid("entry size overflow"))?;
    if proof_entry_size != expected_entry_size {
        return Err(super::invalid(format!(
            "npkg v3 proof_entry_size {proof_entry_size} must equal {NPTB_ENTRY_SIZE}"
        )));
    }
    let verification_depth = read_u32_le(bytes, 536, "npkg v3 verification_depth")?;
    if verification_depth != NPKG_V3_VERIFICATION_DEPTH {
        return Err(super::invalid(format!(
            "npkg v3 verification_depth {verification_depth} must equal {NPKG_V3_VERIFICATION_DEPTH}"
        )));
    }
    let ext_reserved = read_u32_le(bytes, 540, "npkg v3 ext_reserved")?;
    if ext_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 ext_reserved must be 0, got {ext_reserved}")));
    }
    let proof_table_blake3 = read_bytes32(bytes, 544, "npkg v3 proof_table_blake3")?;
    Ok(NpkgV3ExtHeader {
        proof_table_offset,
        proof_table_len,
        proof_entry_count,
        proof_table_blake3,
    })
}

fn validate_nptb_and_nld1_entries(bytes: &[u8], ext: &NpkgV3ExtHeader) -> crate::failures::Result<usize> {
    let table_start = usize::try_from(ext.proof_table_offset).map_err(|_| super::invalid("proof_table_offset cast"))?;
    let table_end_u64 = ext
        .proof_table_offset
        .checked_add(ext.proof_table_len)
        .ok_or_else(|| super::invalid("proof_table end overflow"))?;
    let table_end = usize::try_from(table_end_u64).map_err(|_| super::invalid("proof_table_end cast"))?;
    let nptb_slice = bytes
        .get(table_start..table_end)
        .ok_or_else(|| super::invalid("npkg v3 proof_table slice out of bounds"))?;
    if *blake3::hash(nptb_slice).as_bytes() != ext.proof_table_blake3 {
        return Err(super::invalid("npkg v3 proof_table_blake3 digest mismatch"));
    }
    if nptb_slice.get(0..8) != Some(NPTB_V1_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 NPTB proof table missing NPTB\\x01\\x00\\x00\\x00 magic"));
    }
    let nptb_entry_count = read_u32_le(nptb_slice, 8, "npkg v3 nptb_entry_count")?;
    if nptb_entry_count != ext.proof_entry_count {
        return Err(super::invalid(format!(
            "npkg v3 nptb_entry_count {nptb_entry_count} mismatches extended header proof_entry_count {}",
            ext.proof_entry_count
        )));
    }
    let nptb_reserved = read_u32_le(nptb_slice, 12, "npkg v3 nptb_reserved")?;
    if nptb_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 nptb_reserved must be 0, got {nptb_reserved}")));
    }
    let dir_end = u64::try_from(NPTB_HEADER_SIZE)
        .ok()
        .and_then(|hdr| {
            u64::from(ext.proof_entry_count)
                .checked_mul(u64::try_from(NPTB_ENTRY_SIZE).ok()?)
                .and_then(|entries_len| hdr.checked_add(entries_len))
        })
        .ok_or_else(|| super::invalid("npkg v3 NPTB table length overflow"))?;
    if dir_end > ext.proof_table_len {
        return Err(super::invalid(format!(
            "npkg v3 NPTB proof_table_len {} is smaller than required directory {dir_end}",
            ext.proof_table_len
        )));
    }

    let entry_count_usize =
        usize::try_from(ext.proof_entry_count).map_err(|_| super::invalid("proof_entry_count cast overflow"))?;
    let mut nld1_ranges = Vec::with_capacity(entry_count_usize);
    for idx in 0..entry_count_usize {
        let entry_offset = NPTB_HEADER_SIZE
            .checked_add(
                idx.checked_mul(NPTB_ENTRY_SIZE)
                    .ok_or_else(|| super::invalid("npkg v3 NPTB entry offset overflow"))?,
            )
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry offset overflow"))?;
        let entry_end = entry_offset
            .checked_add(NPTB_ENTRY_SIZE)
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry end overflow"))?;
        let entry = nptb_slice
            .get(entry_offset..entry_end)
            .ok_or_else(|| super::invalid("npkg v3 NPTB entry out of bounds"))?;
        let range = validate_single_nld1_entry(nptb_slice, entry, dir_end, ext.proof_table_len)?;
        nld1_ranges.push(range);
    }
    nld1_ranges.sort_unstable_by_key(|&(start, _)| start);
    for pair in nld1_ranges.windows(2) {
        if let [prev, curr] = pair
            && prev.1 > curr.0
        {
            return Err(super::invalid("npkg v3 contains overlapping NLD1 proof blobs"));
        }
    }
    Ok(entry_count_usize)
}

fn validate_single_nld1_entry(
    proof_table_slice: &[u8],
    entry: &[u8],
    dir_end: u64,
    proof_table_len: u64,
) -> crate::failures::Result<(u64, u64)> {
    let expected_proof_blake3 = read_bytes32(entry, 128, "npkg v3 nld1_b3")?;
    let nld1_off = read_u64_le(entry, 160, "npkg v3 nld1_off")?;
    let nld1_len = read_u64_le(entry, 168, "npkg v3 nld1_len")?;
    let entry_depth = read_u32_le(entry, 184, "npkg v3 entry verification_depth")?;
    if entry_depth != NPKG_V3_VERIFICATION_DEPTH {
        return Err(super::invalid(format!(
            "npkg v3 entry verification_depth {entry_depth} must equal {NPKG_V3_VERIFICATION_DEPTH}"
        )));
    }
    let entry_reserved = read_u32_le(entry, 188, "npkg v3 entry_reserved")?;
    if entry_reserved != 0 {
        return Err(super::invalid(format!("npkg v3 entry_reserved must be 0, got {entry_reserved}")));
    }

    if nld1_off < dir_end || !nld1_off.is_multiple_of(8) {
        return Err(super::invalid(format!(
            "npkg v3 proof-table-relative nld1_off {nld1_off} must be >= {dir_end} and 8-byte aligned"
        )));
    }
    if nld1_len < NLD1_MIN_LEN {
        return Err(super::invalid(format!("npkg v3 nld1_len {nld1_len} is below minimum {NLD1_MIN_LEN}")));
    }
    let nld1_end = nld1_off.checked_add(nld1_len).ok_or_else(|| super::invalid("npkg v3 nld1 range overflow"))?;
    if nld1_end > proof_table_len {
        return Err(super::invalid("npkg v3 NLD1 proof blob extends past end of proof_table"));
    }
    let start_usize = usize::try_from(nld1_off).map_err(|_| super::invalid("nld1_off cast"))?;
    let end_usize = usize::try_from(nld1_end).map_err(|_| super::invalid("nld1_end cast"))?;
    let nld1_slice = proof_table_slice
        .get(start_usize..end_usize)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 proof blob out of bounds"))?;
    validate_nld1_blob(nld1_slice, &expected_proof_blake3)?;
    Ok((nld1_off, nld1_end))
}

fn validate_nld1_blob(nld1_slice: &[u8], expected_proof_blake3: &[u8; 32]) -> crate::failures::Result<()> {
    if nld1_slice.get(0..4) != Some(NLD1_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 NLD1 proof blob missing NLD1 magic"));
    }
    let nld1_version = read_u16_le(nld1_slice, 4, "npkg v3 NLD1 version")?;
    if nld1_version != NLD1_VERSION_V1 {
        return Err(super::invalid(format!(
            "unsupported npkg v3 NLD1 version {nld1_version}: expected {NLD1_VERSION_V1}"
        )));
    }
    let nld1_flags = read_u16_le(nld1_slice, 6, "npkg v3 NLD1 flags")?;
    if nld1_flags != 0 {
        return Err(super::invalid(format!("npkg v3 NLD1 flags must be 0, got {nld1_flags}")));
    }
    let delta_decl_count = read_u32_le(nld1_slice, 44, "npkg v3 NLD1 delta_decl_count")?;
    if delta_decl_count == 0 {
        return Err(super::invalid("npkg v3 NLD1 proof entry declares zero delta declarations"));
    }
    let header_prefix = nld1_slice
        .get(0..NLD1_HEADER_PREFIX_BYTES)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 header prefix truncated"))?;
    let claimed_internal_digest = read_bytes32(nld1_slice, NLD1_HEADER_PREFIX_BYTES, "npkg v3 NLD1 header digest")?;
    let payload_after_header = nld1_slice
        .get(NLD1_HEADER_SIZE..)
        .ok_or_else(|| super::invalid("npkg v3 NLD1 proof blob truncated after 96-byte header"))?;
    if !payload_after_header.is_empty() && !payload_after_header.iter().any(|&byte| byte != 0) {
        return Err(super::invalid("npkg v3 NLD1 proof entry payload is all-zero"));
    }
    let mut internal_hasher = blake3::Hasher::new();
    internal_hasher.update(NLD1_DIGEST_DOMAIN);
    internal_hasher.update(header_prefix);
    internal_hasher.update(payload_after_header);
    if *internal_hasher.finalize().as_bytes() != claimed_internal_digest {
        return Err(super::invalid("npkg v3 NLD1 internal payload BLAKE3 header digest mismatch"));
    }
    if *blake3::hash(nld1_slice).as_bytes() != *expected_proof_blake3 {
        return Err(super::invalid("npkg v3 NLD1 proof_blake3 digest mismatch"));
    }
    Ok(())
}

fn read_u16_le(bytes: &[u8], offset: usize, field: &str) -> crate::failures::Result<u16> {
    let end = offset.checked_add(2).ok_or_else(|| super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset..end).ok_or_else(|| super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 2] = slice.try_into().map_err(|_| super::invalid(format!("{field} length mismatch")))?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], offset: usize, field: &str) -> crate::failures::Result<u32> {
    let end = offset.checked_add(4).ok_or_else(|| super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset..end).ok_or_else(|| super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 4] = slice.try_into().map_err(|_| super::invalid(format!("{field} length mismatch")))?;
    Ok(u32::from_le_bytes(arr))
}

fn read_u64_le(bytes: &[u8], offset: usize, field: &str) -> crate::failures::Result<u64> {
    let end = offset.checked_add(8).ok_or_else(|| super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset..end).ok_or_else(|| super::invalid(format!("{field} truncated")))?;
    let arr: [u8; 8] = slice.try_into().map_err(|_| super::invalid(format!("{field} length mismatch")))?;
    Ok(u64::from_le_bytes(arr))
}

fn read_bytes32(bytes: &[u8], offset: usize, field: &str) -> crate::failures::Result<[u8; 32]> {
    let end = offset.checked_add(32).ok_or_else(|| super::invalid(format!("{field} offset overflow")))?;
    let slice = bytes.get(offset..end).ok_or_else(|| super::invalid(format!("{field} truncated")))?;
    slice.try_into().map_err(|_| super::invalid(format!("{field} length mismatch")))
}

fn validate_bundle_filename(filename: &str) -> crate::failures::Result<()> {
    if filename.is_empty()
        || filename.len() > MAX_BUNDLE_FILENAME_BYTES
        || filename.trim() != filename
        || filename.contains('\0')
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || filename.starts_with('.')
        || !filename.ends_with(".npkg")
        || filename.len() <= ".npkg".len()
    {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json bundle filename '{filename}' must be a traversal-free .npkg leaf name"
        )));
    }
    Ok(())
}

fn validate_non_dev_lms_pubkey_blake3(value: &str, field: &str) -> crate::failures::Result<()> {
    if value.to_ascii_lowercase().contains("dev") {
        return Err(super::invalid(format!("mantle source trust {field} rejects dev LMS public key")));
    }
    if value.eq_ignore_ascii_case(DEV_CI_LMS_PUBKEY_BLAKE3_HEX) {
        return Err(super::invalid(format!("mantle source trust {field} rejects known CI dev LMS public key digest")));
    }
    let decoded = decode_lower_hex::<32>(value, field)?;
    let empty_hash = *blake3::hash(b"").as_bytes();
    let dev_hash = *blake3::hash(b"dev").as_bytes();
    if decoded == [0u8; 32] || decoded == [0xffu8; 32] || decoded == empty_hash || decoded == dev_hash {
        return Err(super::invalid(format!(
            "mantle source trust {field} must be a non-dev, non-placeholder LMS public key BLAKE3 digest"
        )));
    }
    Ok(())
}

fn decode_ed25519_verifying_key(value: &str, field: &str) -> crate::failures::Result<ed25519_dalek::VerifyingKey> {
    let bytes = decode_lower_hex::<32>(value, field)?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes)
        .map_err(|_| super::invalid(format!("mantle source trust has invalid {field}")))
}

fn validate_host(host: &str) -> crate::failures::Result<()> {
    if host.is_empty() || host.len() > MAX_HOST_BYTES || host.contains('\0') || host.trim() != host {
        return Err(super::invalid("mantle source trust host must be a non-empty bounded string without NUL bytes"));
    }
    Ok(())
}

fn validate_clean_absolute_file_path(path: &std::path::Path, field: &str) -> crate::failures::Result<()> {
    let raw = path
        .to_str()
        .ok_or_else(|| super::invalid(format!("mantle source trust {field} must be valid UTF-8")))?;
    if !path.is_absolute() {
        return Err(super::invalid(format!("mantle source trust {field} must be an absolute path")));
    }
    for component in path.components() {
        match component {
            std::path::Component::ParentDir | std::path::Component::CurDir => {
                return Err(super::invalid(format!("mantle source trust {field} must not contain path traversal")));
            }
            std::path::Component::RootDir | std::path::Component::Normal(_) | std::path::Component::Prefix(_) => {}
        }
    }
    validate_absolute_clean_path(raw, field)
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
    if !path.is_absolute() {
        return Err(super::invalid(format!("mantle source trust {field} must be an absolute path")));
    }
    let raw = path
        .to_str()
        .ok_or_else(|| super::invalid(format!("mantle source trust {field} must be valid UTF-8")))?;
    if raw.contains('\0') {
        return Err(super::invalid(format!("mantle source trust {field} must not contain NUL bytes")));
    }
    let open_flags = rustix::fs::OFlags::RDONLY
        | rustix::fs::OFlags::DIRECTORY
        | rustix::fs::OFlags::NOFOLLOW
        | rustix::fs::OFlags::CLOEXEC;
    let mut current_fd = rustix::fs::openat(
        rustix::fs::CWD,
        "/",
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .map_err(|error| super::invalid(format!("mantle source trust {field} failed to open root directory: {error}")))?;
    for component in path.components() {
        match component {
            std::path::Component::RootDir => {}
            std::path::Component::Normal(segment) => {
                let seg_str = segment
                    .to_str()
                    .ok_or_else(|| super::invalid(format!("mantle source trust {field} contains non-UTF-8 segment")))?;
                if seg_str.is_empty() || seg_str.contains('\0') {
                    return Err(super::invalid(format!("mantle source trust {field} contains invalid segment")));
                }
                current_fd = rustix::fs::openat(&current_fd, seg_str, open_flags, rustix::fs::Mode::empty()).map_err(
                    |error| {
                        super::invalid(format!(
                            "mantle source trust {field} segment '{seg_str}' must be a regular non-symlink directory: {error}"
                        ))
                    },
                )?;
            }
            std::path::Component::ParentDir | std::path::Component::CurDir | std::path::Component::Prefix(_) => {
                return Err(super::invalid(format!("mantle source trust {field} must not contain path traversal")));
            }
        }
    }
    Ok(cap_std::fs::Dir::from_std_file(std::fs::File::from(current_fd)))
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

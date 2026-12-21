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
pub const NPKG_FLAG_HAS_EXEC_TEXT: u32 = 1 << 0;
pub const NPKG_FLAG_HAS_WITNESS: u32 = 1 << 1;
pub const NPKG_FLAG_HAS_APPROVAL: u32 = 1 << 2;
pub const NPKG_FLAG_ELF_EXEC: u32 = 1 << 3;
pub const NPKG_FLAG_ELF_DYN: u32 = 1 << 4;
pub const NPKG_FLAG_FAT_MULTI_ISA: u32 = 1 << 5;
pub const NPKG_FLAG_HAS_PROOF_TABLE: u32 = 1 << 6;
pub const NPKG_V3_VERIFICATION_DEPTH: u32 = 3;
pub const NPKG_V3_EXT_HDR_DOMAIN: &[u8] = b"noble-npkg-v3-ext-hdr/v1\0";
pub const NPKG_PAGE_SIZE: u64 = 4096;
pub const NPKG_SYMTAB_ENTRY_SIZE: u32 = 128;
pub const NPKG_SYM_NAME_MAX: usize = 64;
pub const NPKG_SYM_ISA_MAX: usize = 48;
pub const NPKG_MAX_SYMBOLS: u32 = 4096;
pub const NFAT_V1_MAGIC: &[u8; 8] = b"NFAT\x01\x00\x00\x00";
pub const NFAT_HEADER_SIZE: usize = 16;
pub const NFAT_RECORD_SIZE: usize = 64;
pub const NFAT_MAX_SLICES: u32 = 16;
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
pub const SOURCE_GATE_TRUST_FILE: &str = "source-gate-trust.json";

const ELF_MAGIC: [u8; 4] = *b"\x7fELF";
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const EV_CURRENT: u8 = 1;
const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;
const EM_X86_64: u16 = 62;
const EM_AARCH64: u16 = 183;
const EM_RISCV: u16 = 243;
const ELF64_EHDR_SIZE: u16 = 64;
const ELF64_PHENTSIZE: u16 = 56;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_TLS: u32 = 7;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const AARCH64_NOP_LE: [u8; 4] = [0x1f, 0x20, 0x03, 0xd5];
const RISCV64_NOP_LE: [u8; 4] = [0x13, 0x00, 0x00, 0x00];
const SOURCE_GATE_TRUST_MAX_BYTES: u64 = 16_384;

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
    let sections = parse_and_validate_npkg_v3_sections(bytes, total_file_len_actual, &ext)?;
    let symbols = validate_npkg_v3_symtab_and_exec_text(sections.symtab, sections.exec_text, sections.symtab_count)?;
    validate_npkg_v3_payload_and_elf_binding(sections.payload, sections.exec_text, &symbols)?;
    let nld1_entry_count = validate_nptb_and_nld1_entries(bytes, &ext)?;
    Ok(NpkgV3Verification {
        blake3: blake3::hash(bytes),
        size_bytes: total_file_len_actual,
        nld1_entry_count,
    })
}

/// Companion generation-keyed `source-gate-trust.<molten_b3_prefix16>.json` filename so upgrading
/// `molten` and rolling back to `$PREV_GEN` can coexist cleanly in the same state root.
pub fn generation_keyed_trust_filename(molten_bin_hash: blake3::Hash) -> String {
    let hex = molten_bin_hash.to_hex();
    format!("source-gate-trust.{}.json", &hex.as_str()[..16])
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

/// Attempts admission against `source-gate-trust.json`, falling back to the companion
/// generation-keyed `source-gate-trust.<molten_b3_prefix16>.json` when `current_bin_hash` is
/// known (e.g. `Measurement::CurrentProcess` after a rollback to `$PREV_GEN`).
pub(super) fn admit_root_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
    measurement: super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::Accepted> {
    let default_path = crate::node_state::RelativePath::parse(SOURCE_GATE_TRUST_FILE)?;
    let primary_err = if root.try_exists(&default_path)? {
        let primary_bytes = root.read(&default_path, SOURCE_GATE_TRUST_MAX_BYTES)?;
        match admit_measured_with_fs(&primary_bytes, measurement, trusted_ed25519_public_keys, fs) {
            Ok(accepted) => return Ok(accepted),
            Err(err) => Some(err),
        }
    } else {
        None
    };

    if let Some(bin_hash) = current_bin_hash {
        let gen_file = generation_keyed_trust_filename(bin_hash);
        let gen_path = crate::node_state::RelativePath::parse(&gen_file)?;
        if root.try_exists(&gen_path)? {
            let gen_bytes = root.read(&gen_path, SOURCE_GATE_TRUST_MAX_BYTES)?;
            return admit_measured_with_fs(&gen_bytes, measurement, trusted_ed25519_public_keys, fs);
        }
    }

    match primary_err {
        Some(err) => Err(err),
        None => Err(super::invalid(format!(
            "missing {SOURCE_GATE_TRUST_FILE} and no matching generation-keyed source-gate-trust.<prefix16>.json found"
        ))),
    }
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

struct NpkgV3Sections<'a> {
    symtab: &'a [u8],
    symtab_count: u32,
    payload: &'a [u8],
    exec_text: &'a [u8],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum NpkgIsaProfile {
    X86_64Avx512Vl,
    X86_64Avx2,
    X86_64Baseline,
    Aarch64Neon,
    Wasm32,
    Riscv64,
}

impl NpkgIsaProfile {
    const fn from_wire_id(id: u32) -> Option<Self> {
        match id {
            1 => Some(Self::X86_64Avx512Vl),
            2 => Some(Self::X86_64Avx2),
            3 => Some(Self::X86_64Baseline),
            4 => Some(Self::Aarch64Neon),
            5 => Some(Self::Wasm32),
            6 => Some(Self::Riscv64),
            _ => None,
        }
    }

    fn parse_strict(raw: &str) -> Option<Self> {
        match raw {
            "x86_64-avx512vl" => Some(Self::X86_64Avx512Vl),
            "x86_64-avx2" => Some(Self::X86_64Avx2),
            "x86_64-baseline" => Some(Self::X86_64Baseline),
            "aarch64-neon" => Some(Self::Aarch64Neon),
            "wasm32" => Some(Self::Wasm32),
            "riscv64" => Some(Self::Riscv64),
            _ => None,
        }
    }

    const fn expected_e_machine(self) -> Option<u16> {
        match self {
            Self::X86_64Avx512Vl | Self::X86_64Avx2 | Self::X86_64Baseline => Some(EM_X86_64),
            Self::Aarch64Neon => Some(EM_AARCH64),
            Self::Riscv64 => Some(EM_RISCV),
            Self::Wasm32 => None,
        }
    }
}

struct NpkgParsedSymbol {
    exec_offset: usize,
    size_bytes: usize,
    isa: NpkgIsaProfile,
}

fn checked_npkg_section<'a>(
    bytes: &'a [u8],
    total_file_len: u64,
    offset: u64,
    len: u64,
    label: &str,
) -> crate::failures::Result<&'a [u8]> {
    if len == 0 {
        if offset != 0 {
            return Err(super::invalid(format!("npkg v3 empty section {label} must have offset 0")));
        }
        return Ok(&[]);
    }
    let header_u64 = u64::try_from(NPKG_V3_HEADER_SIZE).map_err(|_| super::invalid("header size overflow"))?;
    if offset < header_u64 {
        return Err(super::invalid(format!(
            "npkg v3 section {label} offset {offset} overlaps {NPKG_V3_HEADER_SIZE}-byte header"
        )));
    }
    let end = offset.checked_add(len).ok_or_else(|| super::invalid(format!("npkg v3 {label} range overflow")))?;
    if end > total_file_len {
        return Err(super::invalid(format!("npkg v3 section {label} extends past end of file")));
    }
    let start_usize = usize::try_from(offset).map_err(|_| super::invalid(format!("npkg v3 {label} offset cast")))?;
    let end_usize = usize::try_from(end).map_err(|_| super::invalid(format!("npkg v3 {label} end cast")))?;
    bytes
        .get(start_usize..end_usize)
        .ok_or_else(|| super::invalid(format!("npkg v3 section {label} out of bounds")))
}

fn parse_and_validate_npkg_v3_sections<'a>(
    bytes: &'a [u8],
    total_file_len: u64,
    ext: &NpkgV3ExtHeader,
) -> crate::failures::Result<NpkgV3Sections<'a>> {
    let artifact_blake3 = read_bytes32(bytes, 112, "npkg v3 artifact_blake3")?;
    let symtab_off = read_u64_le(bytes, 144, "npkg v3 symtab_offset")?;
    let symtab_count = read_u32_le(bytes, 152, "npkg v3 symtab_count")?;
    let symtab_entry_size = read_u32_le(bytes, 156, "npkg v3 symtab_entry_size")?;
    let metadata_off = read_u64_le(bytes, 160, "npkg v3 metadata_offset")?;
    let metadata_len = read_u64_le(bytes, 168, "npkg v3 metadata_len")?;
    let payload_off = read_u64_le(bytes, 176, "npkg v3 payload_offset")?;
    let payload_len = read_u64_le(bytes, 184, "npkg v3 payload_len")?;
    let exec_text_off = read_u64_le(bytes, 192, "npkg v3 exec_text_offset")?;
    let exec_text_len = read_u64_le(bytes, 200, "npkg v3 exec_text_len")?;
    let witness_off = read_u64_le(bytes, 208, "npkg v3 witness_offset")?;
    let witness_len = read_u64_le(bytes, 216, "npkg v3 witness_len")?;
    let approval_off = read_u64_le(bytes, 224, "npkg v3 approval_offset")?;
    let approval_len = read_u64_le(bytes, 232, "npkg v3 approval_len")?;

    let symtab_blake3 = read_bytes32(bytes, 256, "npkg v3 symtab_blake3")?;
    let metadata_blake3 = read_bytes32(bytes, 288, "npkg v3 metadata_blake3")?;
    let payload_blake3 = read_bytes32(bytes, 320, "npkg v3 payload_blake3")?;
    let exec_text_blake3 = read_bytes32(bytes, 352, "npkg v3 exec_text_blake3")?;
    let witness_blake3 = read_bytes32(bytes, 384, "npkg v3 witness_blake3")?;
    let approval_blake3 = read_bytes32(bytes, 416, "npkg v3 approval_blake3")?;

    if symtab_count == 0 || symtab_count > NPKG_MAX_SYMBOLS || symtab_entry_size != NPKG_SYMTAB_ENTRY_SIZE {
        return Err(super::invalid(format!(
            "npkg v3 invalid symtab header: count={symtab_count} entry_size={symtab_entry_size}"
        )));
    }
    if metadata_len == 0 || payload_len == 0 || exec_text_len == 0 {
        return Err(super::invalid("npkg v3 metadata, payload, and exec_text sections must all be non-empty"));
    }
    let symtab_len = u64::from(symtab_count)
        .checked_mul(u64::from(symtab_entry_size))
        .ok_or_else(|| super::invalid("npkg v3 symtab length overflow"))?;

    let symtab = checked_npkg_section(bytes, total_file_len, symtab_off, symtab_len, "symtab")?;
    let metadata = checked_npkg_section(bytes, total_file_len, metadata_off, metadata_len, "metadata")?;
    let payload = checked_npkg_section(bytes, total_file_len, payload_off, payload_len, "payload")?;
    let exec_text = checked_npkg_section(bytes, total_file_len, exec_text_off, exec_text_len, "exec_text")?;
    let witness = checked_npkg_section(bytes, total_file_len, witness_off, witness_len, "witness")?;
    let approval = checked_npkg_section(bytes, total_file_len, approval_off, approval_len, "approval")?;

    let mut regions: Vec<(u64, u64)> = Vec::with_capacity(8);
    let header_u64 = u64::try_from(NPKG_V3_HEADER_SIZE).map_err(|_| super::invalid("header size overflow"))?;
    regions.push((0, header_u64));
    for (off, len) in [
        (symtab_off, symtab_len),
        (metadata_off, metadata_len),
        (payload_off, payload_len),
        (exec_text_off, exec_text_len),
        (witness_off, witness_len),
        (approval_off, approval_len),
        (ext.proof_table_offset, ext.proof_table_len),
    ] {
        if len > 0 {
            let end = off.checked_add(len).ok_or_else(|| super::invalid("npkg v3 section region overflow"))?;
            regions.push((off, end));
        }
    }
    regions.sort_unstable();
    for pair in regions.windows(2) {
        if let [prev, curr] = pair
            && prev.1 > curr.0
        {
            return Err(super::invalid(
                "npkg v3 sections overlap (header/symtab/metadata/payload/exec_text/proof_table must be pairwise disjoint)",
            ));
        }
    }

    if *blake3::hash(symtab).as_bytes() != symtab_blake3 {
        return Err(super::invalid("npkg v3 symtab_blake3 digest mismatch"));
    }
    if *blake3::hash(metadata).as_bytes() != metadata_blake3 {
        return Err(super::invalid("npkg v3 metadata_blake3 digest mismatch"));
    }
    let payload_digest = *blake3::hash(payload).as_bytes();
    if payload_digest != payload_blake3 {
        return Err(super::invalid("npkg v3 payload_blake3 digest mismatch"));
    }
    if artifact_blake3 != [0u8; 32] && artifact_blake3 != payload_digest {
        return Err(super::invalid("npkg v3 artifact_blake3 does not match payload digest"));
    }
    if *blake3::hash(exec_text).as_bytes() != exec_text_blake3 {
        return Err(super::invalid("npkg v3 exec_text_blake3 digest mismatch"));
    }
    if witness_len > 0 && *blake3::hash(witness).as_bytes() != witness_blake3 {
        return Err(super::invalid("npkg v3 witness_blake3 digest mismatch"));
    }
    if approval_len > 0 && *blake3::hash(approval).as_bytes() != approval_blake3 {
        return Err(super::invalid("npkg v3 approval_blake3 digest mismatch"));
    }

    Ok(NpkgV3Sections {
        symtab,
        symtab_count,
        payload,
        exec_text,
    })
}

fn decode_npkg_nul_padded_ascii<'a>(slice: &'a [u8], field: &str) -> crate::failures::Result<&'a str> {
    let first_nul = slice
        .iter()
        .position(|&byte| byte == 0)
        .ok_or_else(|| super::invalid(format!("npkg v3 {field} missing NUL terminator")))?;
    if first_nul == 0 {
        return Err(super::invalid(format!("npkg v3 {field} must not be empty")));
    }
    if slice[first_nul..].iter().any(|&byte| byte != 0) {
        return Err(super::invalid(format!("npkg v3 {field} has non-zero trailing padding")));
    }
    let raw = &slice[..first_nul];
    if raw.iter().any(|&byte| byte < 0x20 || byte == 0x7f) {
        return Err(super::invalid(format!("npkg v3 {field} contains control bytes")));
    }
    std::str::from_utf8(raw).map_err(|_| super::invalid(format!("npkg v3 {field} is not valid UTF-8")))
}

fn verify_npkg_exec_gap_padding(gap: &[u8], gap_offset: usize, isa: NpkgIsaProfile) -> crate::failures::Result<()> {
    if gap.is_empty() {
        return Ok(());
    }
    match isa {
        NpkgIsaProfile::X86_64Baseline | NpkgIsaProfile::X86_64Avx2 | NpkgIsaProfile::X86_64Avx512Vl => {
            if gap.iter().any(|&byte| byte != 0x00 && byte != 0x90 && byte != 0xcc) {
                return Err(super::invalid("npkg v3 exec_text x86_64 gap contains non-inert bytes"));
            }
            Ok(())
        }
        NpkgIsaProfile::Aarch64Neon => {
            if gap.iter().all(|&byte| byte == 0x00) {
                return Ok(());
            }
            if !gap_offset.is_multiple_of(4) || !gap.len().is_multiple_of(4) {
                return Err(super::invalid("npkg v3 exec_text aarch64 gap is not 4-byte aligned"));
            }
            if gap.chunks_exact(4).any(|word| word != [0, 0, 0, 0] && word != AARCH64_NOP_LE) {
                return Err(super::invalid("npkg v3 exec_text aarch64 gap contains non-inert words"));
            }
            Ok(())
        }
        NpkgIsaProfile::Riscv64 => {
            if gap.iter().all(|&byte| byte == 0x00) {
                return Ok(());
            }
            if !gap_offset.is_multiple_of(4) || !gap.len().is_multiple_of(4) {
                return Err(super::invalid("npkg v3 exec_text riscv64 gap is not 4-byte aligned"));
            }
            if gap.chunks_exact(4).any(|word| word != [0, 0, 0, 0] && word != RISCV64_NOP_LE) {
                return Err(super::invalid("npkg v3 exec_text riscv64 gap contains non-inert words"));
            }
            Ok(())
        }
        NpkgIsaProfile::Wasm32 => {
            if gap.iter().any(|&byte| byte != 0x00) {
                return Err(super::invalid("npkg v3 exec_text wasm32 gap contains non-zero bytes"));
            }
            Ok(())
        }
    }
}

fn validate_npkg_v3_symtab_and_exec_text(
    symtab: &[u8],
    exec_text: &[u8],
    symtab_count: u32,
) -> crate::failures::Result<Vec<NpkgParsedSymbol>> {
    let count = usize::try_from(symtab_count).map_err(|_| super::invalid("symtab_count cast"))?;
    let entry_size = usize::try_from(NPKG_SYMTAB_ENTRY_SIZE).map_err(|_| super::invalid("symtab_entry_size cast"))?;
    let mut symbols = Vec::with_capacity(count);
    let mut intervals: Vec<(usize, usize, NpkgIsaProfile)> = Vec::with_capacity(count);
    let mut seen: std::collections::BTreeSet<(String, NpkgIsaProfile)> = std::collections::BTreeSet::new();

    for idx in 0..count {
        let base = idx.checked_mul(entry_size).ok_or_else(|| super::invalid("symtab entry offset overflow"))?;
        let entry = symtab.get(base..base + entry_size).ok_or_else(|| super::invalid("symtab entry truncated"))?;
        let name = decode_npkg_nul_padded_ascii(&entry[0..NPKG_SYM_NAME_MAX], "symtab symbol name")?;
        let offset = read_u32_le(entry, 64, "symtab exec_offset")?;
        let size = read_u32_le(entry, 68, "symtab size")?;
        let sym_reserved = read_u32_le(entry, 76, "symtab reserved")?;
        if sym_reserved != 0 || size == 0 {
            return Err(super::invalid("npkg v3 symtab entry has non-zero reserved field or zero size"));
        }
        let start = usize::try_from(offset).map_err(|_| super::invalid("symtab offset cast"))?;
        let sz = usize::try_from(size).map_err(|_| super::invalid("symtab size cast"))?;
        let end = start.checked_add(sz).ok_or_else(|| super::invalid("symtab span overflow"))?;
        if end > exec_text.len() {
            return Err(super::invalid("npkg v3 symtab symbol extends past exec_text"));
        }
        let isa_raw = decode_npkg_nul_padded_ascii(&entry[80..80 + NPKG_SYM_ISA_MAX], "symtab isa")?;
        let isa = NpkgIsaProfile::parse_strict(isa_raw)
            .ok_or_else(|| super::invalid(format!("npkg v3 unsupported symtab ISA `{isa_raw}`")))?;
        if matches!(isa, NpkgIsaProfile::Aarch64Neon | NpkgIsaProfile::Riscv64)
            && (!start.is_multiple_of(4) || !sz.is_multiple_of(4))
        {
            return Err(super::invalid("npkg v3 aarch64/riscv64 symbol span is not 4-byte aligned"));
        }
        if !seen.insert((name.to_owned(), isa)) {
            return Err(super::invalid(format!("npkg v3 duplicate symtab entry `{name}` for ISA `{isa_raw}`")));
        }
        intervals.push((start, end, isa));
        symbols.push(NpkgParsedSymbol {
            exec_offset: start,
            size_bytes: sz,
            isa,
        });
    }

    intervals.sort_unstable_by_key(|&(start, end, _)| (start, end));
    let mut cursor = 0usize;
    let mut prev_isa: Option<NpkgIsaProfile> = None;
    for &(start, end, isa) in &intervals {
        if start < cursor {
            return Err(super::invalid("npkg v3 symtab contains overlapping exec_text intervals"));
        }
        let gap_isa = prev_isa.unwrap_or(isa);
        verify_npkg_exec_gap_padding(&exec_text[cursor..start], cursor, gap_isa)?;
        cursor = end;
        prev_isa = Some(isa);
    }
    if let Some(last_isa) = prev_isa {
        verify_npkg_exec_gap_padding(&exec_text[cursor..], cursor, last_isa)?;
    }
    Ok(symbols)
}

fn validate_npkg_v3_payload_and_elf_binding(
    payload: &[u8],
    exec_text: &[u8],
    symbols: &[NpkgParsedSymbol],
) -> crate::failures::Result<()> {
    let mut syms_by_isa: std::collections::BTreeMap<NpkgIsaProfile, Vec<(usize, usize)>> =
        std::collections::BTreeMap::new();
    for sym in symbols {
        syms_by_isa.entry(sym.isa).or_default().push((sym.exec_offset, sym.exec_offset + sym.size_bytes));
    }
    for spans in syms_by_isa.values_mut() {
        spans.sort_unstable();
    }

    if payload.get(0..8) == Some(NFAT_V1_MAGIC.as_slice()) {
        return validate_nfat_payload_and_elf_binding(payload, exec_text, symbols, &syms_by_isa);
    }
    if payload.get(0..4) == Some(ELF_MAGIC.as_slice()) {
        if syms_by_isa.len() != 1 {
            return Err(super::invalid("npkg v3 single-ELF64 payload must have symbols for exactly one ISA"));
        }
        let (&isa, spans) = syms_by_isa
            .iter()
            .next()
            .ok_or_else(|| super::invalid("npkg v3 single-ELF64 payload has no symbols"))?;
        let expected_machine = isa
            .expected_e_machine()
            .ok_or_else(|| super::invalid("npkg v3 non-ELF ISA cannot carry raw ELF64 payload"))?;
        let pf_x_bytes = validate_elf64_and_extract_pf_x(payload, expected_machine, isa)?;
        return verify_exec_text_matches_pf_x(exec_text, symbols, isa, spans, &pf_x_bytes);
    }
    Err(super::invalid("npkg v3 payload must be a valid NFAT\\x01\\x00\\x00\\x00 directory or ELF64 binary"))
}

fn validate_nfat_payload_and_elf_binding(
    payload: &[u8],
    exec_text: &[u8],
    symbols: &[NpkgParsedSymbol],
    syms_by_isa: &std::collections::BTreeMap<NpkgIsaProfile, Vec<(usize, usize)>>,
) -> crate::failures::Result<()> {
    if payload.len() < NFAT_HEADER_SIZE {
        return Err(super::invalid("npkg v3 NFAT payload header truncated"));
    }
    let slice_count = read_u32_le(payload, 8, "npkg v3 NFAT slice_count")?;
    let nfat_reserved = read_u32_le(payload, 12, "npkg v3 NFAT reserved")?;
    if nfat_reserved != 0 || slice_count == 0 || slice_count > NFAT_MAX_SLICES {
        return Err(super::invalid(format!(
            "npkg v3 NFAT invalid header: slice_count={slice_count} reserved={nfat_reserved}"
        )));
    }
    let count_usize = usize::try_from(slice_count).map_err(|_| super::invalid("NFAT slice_count cast"))?;
    let dir_end = NFAT_HEADER_SIZE
        .checked_add(count_usize.checked_mul(NFAT_RECORD_SIZE).ok_or_else(|| super::invalid("NFAT dir overflow"))?)
        .ok_or_else(|| super::invalid("NFAT dir end overflow"))?;
    if dir_end > payload.len() {
        return Err(super::invalid("npkg v3 NFAT directory extends past payload"));
    }

    let mut seen_isas = std::collections::BTreeSet::new();
    let mut cursor = dir_end;
    for idx in 0..count_usize {
        let rec_off = NFAT_HEADER_SIZE + idx * NFAT_RECORD_SIZE;
        let isa_wire_id = read_u32_le(payload, rec_off, "NFAT isa_wire_id")?;
        let res0 = read_u32_le(payload, rec_off + 4, "NFAT reserved0")?;
        let slice_off = read_u64_le(payload, rec_off + 8, "NFAT slice_offset")?;
        let slice_len = read_u64_le(payload, rec_off + 16, "NFAT slice_len")?;
        let res1 = read_u64_le(payload, rec_off + 24, "NFAT reserved1")?;
        let slice_b3 = read_bytes32(payload, rec_off + 32, "NFAT slice_blake3")?;
        if res0 != 0 || res1 != 0 || slice_len == 0 || !slice_off.is_multiple_of(8) {
            return Err(super::invalid("npkg v3 NFAT slice record has invalid alignment, length, or reserved bytes"));
        }
        let isa = NpkgIsaProfile::from_wire_id(isa_wire_id)
            .ok_or_else(|| super::invalid(format!("npkg v3 NFAT unsupported ISA wire id {isa_wire_id}")))?;
        if !seen_isas.insert(isa) {
            return Err(super::invalid("npkg v3 NFAT contains duplicate ISA slice"));
        }
        let start = usize::try_from(slice_off).map_err(|_| super::invalid("NFAT slice_offset cast"))?;
        let len = usize::try_from(slice_len).map_err(|_| super::invalid("NFAT slice_len cast"))?;
        let end = start.checked_add(len).ok_or_else(|| super::invalid("NFAT slice end overflow"))?;
        if start < cursor || end > payload.len() {
            return Err(super::invalid("npkg v3 NFAT slice out of bounds or overlapping"));
        }
        cursor = end;
        let slice_bytes = &payload[start..end];
        if *blake3::hash(slice_bytes).as_bytes() != slice_b3 {
            return Err(super::invalid("npkg v3 NFAT slice BLAKE3 digest mismatch"));
        }
        let isa_spans = syms_by_isa
            .get(&isa)
            .ok_or_else(|| super::invalid("npkg v3 NFAT slice has no corresponding symtab entries"))?;
        if let Some(expected_machine) = isa.expected_e_machine() {
            let pf_x_bytes = validate_elf64_and_extract_pf_x(slice_bytes, expected_machine, isa)?;
            verify_exec_text_matches_pf_x(exec_text, symbols, isa, isa_spans, &pf_x_bytes)?;
        }
    }
    for isa in syms_by_isa.keys() {
        if !seen_isas.contains(isa) {
            return Err(super::invalid("npkg v3 symtab ISA missing corresponding NFAT slice"));
        }
    }
    Ok(())
}

fn validate_elf64_and_extract_pf_x(
    elf: &[u8],
    expected_e_machine: u16,
    isa: NpkgIsaProfile,
) -> crate::failures::Result<Vec<u8>> {
    if elf.len() < usize::from(ELF64_EHDR_SIZE) {
        return Err(super::invalid("npkg v3 ELF64 slice truncated below 64-byte header"));
    }
    if elf[0..4] != ELF_MAGIC || elf[4] != ELFCLASS64 || elf[5] != ELFDATA2LSB || elf[6] != EV_CURRENT {
        return Err(super::invalid("npkg v3 ELF64 slice invalid e_ident (requires 64-bit little-endian ELF)"));
    }
    let e_type = read_u16_le(elf, 16, "ELF64 e_type")?;
    if e_type != ET_EXEC && e_type != ET_DYN {
        return Err(super::invalid(format!("npkg v3 ELF64 unsupported e_type {e_type}")));
    }
    let e_machine = read_u16_le(elf, 18, "ELF64 e_machine")?;
    if e_machine != expected_e_machine {
        return Err(super::invalid(format!(
            "npkg v3 ELF64 e_machine {e_machine} mismatches expected {expected_e_machine}"
        )));
    }
    let e_version = read_u32_le(elf, 20, "ELF64 e_version")?;
    if e_version != u32::from(EV_CURRENT) {
        return Err(super::invalid("npkg v3 ELF64 invalid e_version"));
    }
    let e_entry = read_u64_le(elf, 24, "ELF64 e_entry")?;
    if matches!(isa, NpkgIsaProfile::Aarch64Neon | NpkgIsaProfile::Riscv64) && !e_entry.is_multiple_of(4) {
        return Err(super::invalid("npkg v3 ELF64 entry point is not 4-byte aligned"));
    }
    let e_phoff = read_u64_le(elf, 32, "ELF64 e_phoff")?;
    let e_ehsize = read_u16_le(elf, 52, "ELF64 e_ehsize")?;
    let e_phentsize = read_u16_le(elf, 54, "ELF64 e_phentsize")?;
    let e_phnum = read_u16_le(elf, 56, "ELF64 e_phnum")?;
    if e_ehsize != ELF64_EHDR_SIZE
        || e_phentsize != ELF64_PHENTSIZE
        || e_phnum == 0
        || e_phoff < u64::from(ELF64_EHDR_SIZE)
    {
        return Err(super::invalid("npkg v3 ELF64 invalid program header table geometry"));
    }
    let elf_len_u64 = u64::try_from(elf.len()).map_err(|_| super::invalid("ELF64 size overflow"))?;
    let ph_table_end = e_phoff
        .checked_add(
            u64::from(e_phnum)
                .checked_mul(u64::from(ELF64_PHENTSIZE))
                .ok_or_else(|| super::invalid("ELF64 phdr table size overflow"))?,
        )
        .ok_or_else(|| super::invalid("ELF64 phdr table end overflow"))?;
    if ph_table_end > elf_len_u64 {
        return Err(super::invalid("npkg v3 ELF64 program header table extends past EOF"));
    }

    let phoff = usize::try_from(e_phoff).map_err(|_| super::invalid("ELF64 phoff cast"))?;
    let phent = usize::from(ELF64_PHENTSIZE);
    let mut pf_x_bytes: Vec<u8> = Vec::new();
    let mut pf_x_count = 0usize;
    let mut entry_in_pf_x = false;
    let mut load_vaddrs: Vec<(u64, u64)> = Vec::new();

    for idx in 0..usize::from(e_phnum) {
        let base = phoff + idx * phent;
        let p_type = read_u32_le(elf, base, "ELF64 p_type")?;
        let p_flags = read_u32_le(elf, base + 4, "ELF64 p_flags")?;
        if p_type == PT_INTERP || p_type == PT_TLS || p_type == PT_DYNAMIC {
            return Err(super::invalid("npkg v3 ELF64 forbids PT_INTERP, PT_TLS, and PT_DYNAMIC segments"));
        }
        if p_type == PT_GNU_STACK && (p_flags & PF_X) != 0 {
            return Err(super::invalid("npkg v3 ELF64 forbids executable PT_GNU_STACK"));
        }
        if p_type == PT_LOAD {
            if (p_flags & (PF_W | PF_X)) == (PF_W | PF_X) {
                return Err(super::invalid("npkg v3 ELF64 W^X violation: PT_LOAD has both PF_W and PF_X"));
            }
            let p_offset = read_u64_le(elf, base + 8, "ELF64 p_offset")?;
            let p_vaddr = read_u64_le(elf, base + 16, "ELF64 p_vaddr")?;
            let p_filesz = read_u64_le(elf, base + 32, "ELF64 p_filesz")?;
            let p_memsz = read_u64_le(elf, base + 40, "ELF64 p_memsz")?;
            let p_align = read_u64_le(elf, base + 48, "ELF64 p_align")?;
            let is_exec = (p_flags & PF_X) != 0;
            if p_filesz > p_memsz || (is_exec && (p_filesz != p_memsz || p_filesz == 0)) {
                return Err(super::invalid("npkg v3 ELF64 PT_LOAD(PF_X) must have non-zero p_filesz == p_memsz"));
            }
            let file_end = p_offset.checked_add(p_filesz).ok_or_else(|| super::invalid("ELF64 file range overflow"))?;
            if file_end > elf_len_u64 {
                return Err(super::invalid("npkg v3 ELF64 PT_LOAD extends past EOF"));
            }
            let vaddr_end = p_vaddr.checked_add(p_memsz).ok_or_else(|| super::invalid("ELF64 vaddr range overflow"))?;
            if p_align > 1 && (!p_align.is_power_of_two() || (p_offset % p_align) != (p_vaddr % p_align)) {
                return Err(super::invalid("npkg v3 ELF64 PT_LOAD alignment mismatch"));
            }
            if (p_offset % NPKG_PAGE_SIZE) != (p_vaddr % NPKG_PAGE_SIZE) {
                return Err(super::invalid("npkg v3 ELF64 PT_LOAD page offset mismatch"));
            }
            load_vaddrs.push((p_vaddr, vaddr_end));
            if is_exec {
                pf_x_count += 1;
                if e_entry != 0 && e_entry >= p_vaddr && e_entry < vaddr_end {
                    entry_in_pf_x = true;
                }
                let start = usize::try_from(p_offset).map_err(|_| super::invalid("ELF64 p_offset cast"))?;
                let end = usize::try_from(file_end).map_err(|_| super::invalid("ELF64 file_end cast"))?;
                pf_x_bytes.extend_from_slice(
                    elf.get(start..end).ok_or_else(|| super::invalid("ELF64 PF_X slice out of bounds"))?,
                );
            }
        }
    }

    load_vaddrs.sort_unstable();
    for pair in load_vaddrs.windows(2) {
        if let [prev, curr] = pair
            && prev.1 > curr.0
        {
            return Err(super::invalid("npkg v3 ELF64 PT_LOAD segments overlap in virtual memory"));
        }
    }
    if pf_x_count != 1 || pf_x_bytes.is_empty() {
        return Err(super::invalid(format!(
            "npkg v3 ELF64 must contain exactly 1 non-empty PT_LOAD(PF_X) segment, found {pf_x_count}"
        )));
    }
    if e_entry != 0 && !entry_in_pf_x {
        return Err(super::invalid("npkg v3 ELF64 e_entry lies outside PT_LOAD(PF_X)"));
    }
    Ok(pf_x_bytes)
}

fn verify_exec_text_matches_pf_x(
    exec_text: &[u8],
    all_symbols: &[NpkgParsedSymbol],
    isa: NpkgIsaProfile,
    isa_spans: &[(usize, usize)],
    elf_pf_x_bytes: &[u8],
) -> crate::failures::Result<()> {
    let total_sym_bytes: usize = isa_spans.iter().map(|&(s, e)| e - s).sum();
    let mut concat = Vec::with_capacity(total_sym_bytes);
    for &(start, end) in isa_spans {
        let slice =
            exec_text.get(start..end).ok_or_else(|| super::invalid("npkg v3 symbol exec_text out of bounds"))?;
        concat.extend_from_slice(slice);
    }
    if elf_pf_x_bytes == concat.as_slice() {
        return Ok(());
    }

    if let (Some(&(first_start, _)), Some(&(_, last_end))) = (isa_spans.first(), isa_spans.last())
        && let Some(end) = first_start.checked_add(elf_pf_x_bytes.len())
        && end >= last_end
        && end <= exec_text.len()
    {
        let overlaps_other_isa = all_symbols
            .iter()
            .any(|sym| sym.isa != isa && sym.exec_offset < end && (sym.exec_offset + sym.size_bytes) > first_start);
        if !overlaps_other_isa
            && let Some(contiguous) = exec_text.get(first_start..end)
            && elf_pf_x_bytes == contiguous
            && verify_npkg_exec_gap_padding(&exec_text[last_end..end], last_end, isa).is_ok()
        {
            return Ok(());
        }
    }

    Err(super::invalid("npkg v3 split-brain detected: ELF64 PT_LOAD(PF_X) bytes do not match exec_text"))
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

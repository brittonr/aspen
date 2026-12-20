//! Zero-Nix Mantle Fleet TCB source-binding admission (`molten-node-source-trust-v2-mantle`).
//!
//! Pure Rust, fail-closed, zero `nix` subprocesses, zero network access.
//!
//! Security model and explicit non-claims:
//! - Operator Ed25519 public keys MUST be pinned outside the mutable `source-gate-trust.json`
//!   (explicit allowlist, `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`, or
//!   `/etc/molten/trusted-source-gate-pubkeys.json`). Self-signed unpinned keys fail closed.
//! - Every pinned `.npkg` bundle listed in `fleet-tcb-pins.json` is opened via `O_NOFOLLOW` inside
//!   `fleet_tcb_ca_dir`, verified against its pinned BLAKE3 digest, and structurally checked for
//!   `.npkg v3` header magic (`NPKG`), version `3`, `NPTB` proof-table header magic, and non-zero
//!   non-truncated `NLD1` proof entries.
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
pub const NPKG_MAGIC: &[u8; 4] = b"NPKG";
pub const NPKG_VERSION_V3: u16 = 3;
pub const NPTB_MAGIC: &[u8; 4] = b"NPTB";
pub const NLD1_MAGIC: &[u8; 4] = b"NLD1";

const FLEET_TCB_PINS_MAX_BYTES: u64 = 1_048_576;
const FLEET_TCB_NPKG_MAX_BYTES: u64 = 128 * 1024 * 1024;
const FLEET_TCB_TOTAL_NPKG_MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FLEET_TCB_BUNDLES: usize = 256;
const TRUSTED_PUBKEYS_MAX_BYTES: u64 = 65_536;
const MAX_TRUSTED_PUBKEYS: usize = 64;
const MAX_HOST_BYTES: usize = 255;
const MAX_BUNDLE_FILENAME_BYTES: usize = 255;
const NPKG_MIN_BYTES: usize = 18;
const NLD1_MIN_PAYLOAD_BYTES: usize = 4;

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
    pub filename: String,
    pub blake3: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lms_pubkey_blake3: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FleetTcbPinsManifest {
    pub schema: String,
    pub total_dual_isa_kernels: u64,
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

/// Loads a pinned operator Ed25519 public-key allowlist from a regular file on disk.
pub fn load_trusted_ed25519_public_keys_from_file(path: &std::path::Path) -> crate::failures::Result<Vec<String>> {
    let file = std::fs::File::open(path).map_err(|error| {
        super::invalid(format!(
            "failed to open pinned operator trust roots at {} (or set {TRUSTED_SOURCE_GATE_PUBKEYS_ENV}): {error}",
            path.display()
        ))
    })?;
    let metadata = file.metadata().map_err(crate::failures::Failure::from)?;
    if !metadata.is_file() || metadata.len() > TRUSTED_PUBKEYS_MAX_BYTES {
        return Err(super::invalid("trusted source-gate pubkeys path must be a bounded regular file"));
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, TRUSTED_PUBKEYS_MAX_BYTES + 1), &mut bytes)
        .map_err(crate::failures::Failure::from)?;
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

/// Validates `fleet-tcb-pins.json` bytes (schema, kernel count, non-empty unique `bundles`,
/// traversal-free `.npkg` filenames, 64-lowercase-hex BLAKE3 digests, and non-dev
/// `lms_pubkey_blake3` if present) and returns their BLAKE3 hash.
pub fn validate_fleet_tcb_pins_bytes(bytes: &[u8]) -> crate::failures::Result<blake3::Hash> {
    parse_and_validate_fleet_tcb_pins_bytes(bytes).map(|(hash, _)| hash)
}

/// Validates structural integrity of an `.npkg v3` bundle:
/// - `NPKG` 4-byte header magic at offset 0
/// - little-endian version `3` at offset 4
/// - `NPTB` proof-table header magic following the header
/// - at least one non-truncated, non-zero `NLD1` proof entry following `NPTB`
///
/// Honest non-claim: this validates BLAKE3 + `.npkg v3` structural layout only; it does NOT replay
/// Lean CIC proof terms or verify LMS signatures.
pub fn validate_npkg_v3_bytes(bytes: &[u8]) -> crate::failures::Result<NpkgV3Verification> {
    if bytes.len() < NPKG_MIN_BYTES {
        return Err(super::invalid("npkg v3 bundle is truncated below minimum header and proof-table size"));
    }
    if bytes.get(0..4) != Some(NPKG_MAGIC.as_slice()) {
        return Err(super::invalid("npkg v3 bundle missing NPKG header magic"));
    }
    let version_lo = *bytes.get(4).ok_or_else(|| super::invalid("npkg v3 bundle truncated at version"))?;
    let version_hi = *bytes.get(5).ok_or_else(|| super::invalid("npkg v3 bundle truncated at version"))?;
    let version = u16::from_le_bytes([version_lo, version_hi]);
    if version != NPKG_VERSION_V3 {
        return Err(super::invalid(format!("unsupported npkg bundle version {version}: expected {NPKG_VERSION_V3}")));
    }
    let tail = bytes.get(6..).ok_or_else(|| super::invalid("npkg v3 bundle truncated after version"))?;
    let Some(nptb_rel) = find_magic(tail, NPTB_MAGIC) else {
        return Err(super::invalid("npkg v3 bundle missing NPTB proof-table header magic"));
    };
    let after_nptb = tail
        .get(nptb_rel + NPTB_MAGIC.len()..)
        .ok_or_else(|| super::invalid("npkg v3 bundle truncated after NPTB header"))?;
    let nld1_entry_count = count_valid_nld1_entries(after_nptb)?;
    let size_bytes = u64::try_from(bytes.len()).map_err(|_| super::invalid("npkg v3 bundle size overflow"))?;
    Ok(NpkgV3Verification {
        blake3: blake3::hash(bytes),
        size_bytes,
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
    if manifest.total_dual_isa_kernels < FLEET_TCB_MIN_DUAL_ISA_KERNELS {
        return Err(super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {} is below minimum {FLEET_TCB_MIN_DUAL_ISA_KERNELS}",
            manifest.total_dual_isa_kernels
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
        verified_bundles.push(VerifiedFleetTcbBundle {
            filename: bundle.filename.clone(),
            blake3_ref: crate::codec::content_ref_from_blake3_hash(verification.blake3),
            size_bytes: verification.size_bytes,
            nld1_entry_count: verification.nld1_entry_count,
        });
    }
    Ok(VerifiedFleetTcbCaDir {
        pins_hash,
        verified_bundles,
        non_claims: MantleAdmissionNonClaims::STRUCTURAL_AND_BLAKE3_ONLY,
    })
}

fn find_magic(haystack: &[u8], needle: &[u8; 4]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn count_valid_nld1_entries(after_nptb: &[u8]) -> crate::failures::Result<usize> {
    let mut nld1_entry_count: usize = 0;
    let mut cursor: usize = 0;
    while let Some(slice) = after_nptb.get(cursor..) {
        let Some(rel) = find_magic(slice, NLD1_MAGIC) else {
            break;
        };
        let payload_start = cursor
            .checked_add(rel)
            .and_then(|pos| pos.checked_add(NLD1_MAGIC.len()))
            .ok_or_else(|| super::invalid("npkg v3 NLD1 offset overflow"))?;
        let remaining = after_nptb
            .get(payload_start..)
            .ok_or_else(|| super::invalid("npkg v3 bundle has truncated NLD1 proof entry"))?;
        if remaining.len() < NLD1_MIN_PAYLOAD_BYTES {
            return Err(super::invalid("npkg v3 bundle has truncated NLD1 proof entry"));
        }
        if !remaining.iter().any(|&byte| byte != 0) {
            return Err(super::invalid("npkg v3 bundle has all-zero NLD1 proof entry payload"));
        }
        nld1_entry_count =
            nld1_entry_count.checked_add(1).ok_or_else(|| super::invalid("npkg v3 NLD1 entry count overflow"))?;
        cursor = payload_start;
    }
    if nld1_entry_count == 0 {
        return Err(super::invalid("npkg v3 bundle NPTB proof table contains zero NLD1 proof entries"));
    }
    Ok(nld1_entry_count)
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

//! Operator Ed25519 key generation, parsing, canonical signing messages, and pinned allowlists.

// pqc-interop-quarantine: molten-node-source-trust-v2-mantle Ed25519 operator key parsing and
// allowlist interop

pub(super) struct PinnedEd25519Allowlist {
    keys: std::collections::BTreeMap<String, ed25519_dalek::VerifyingKey>,
}

impl PinnedEd25519Allowlist {
    pub(super) fn from_hex_keys(keys: &[String]) -> crate::failures::Result<Self> {
        if keys.is_empty() {
            return Err(super::super::invalid(
                "mantle source trust requires a non-empty pinned ed25519 public-key allowlist",
            ));
        }
        if keys.len() > super::types::MAX_TRUSTED_PUBKEYS {
            return Err(super::super::invalid(format!(
                "mantle source trust pinned allowlist exceeds maximum of {} keys",
                super::types::MAX_TRUSTED_PUBKEYS
            )));
        }
        let mut map = std::collections::BTreeMap::new();
        for key_hex in keys {
            let verifying_key = super::verify::decode_ed25519_verifying_key(
                key_hex,
                crate::codec::FieldLabel("trusted_ed25519_public_keys"),
            )?;
            if map.insert(key_hex.clone(), verifying_key).is_some() {
                return Err(super::super::invalid(format!(
                    "mantle source trust pinned allowlist contains duplicate key {key_hex}"
                )));
            }
        }
        debug_assert_eq!(map.len(), keys.len());
        debug_assert!(map.len() <= super::types::MAX_TRUSTED_PUBKEYS);
        Ok(Self { keys: map })
    }

    pub(super) fn lookup(&self, key_hex: &str) -> crate::failures::Result<&ed25519_dalek::VerifyingKey> {
        self.keys.get(key_hex).ok_or_else(|| {
            super::super::invalid(
                "mantle source trust ed25519_public_key is not in pinned operator allowlist (self-signed or untrusted key rejected)",
            )
        })
    }
}

/// Canonical domain-separated signing payload for `molten-node-source-trust-v2-mantle`.
pub fn canonical_signing_message(input: super::admission::SigningMessageInput<'_>) -> String {
    let super::admission::SigningMessageInput {
        host,
        molten_bin_path,
        molten_bin_blake3,
        fleet_tcb_ca_dir,
        fleet_tcb_pins_blake3,
    } = input;
    format!(
        "{}\0{host}\0{molten_bin_path}\0{molten_bin_blake3}\0{fleet_tcb_ca_dir}\0{fleet_tcb_pins_blake3}",
        super::types::MANTLE_TRUST_SCHEMA
    )
}

/// Generates a fresh 32-byte Ed25519 signing seed using an explicit
/// [`crate::fabric_time::CryptographicEntropySource`] port.
pub fn generate_ed25519_seed_with(
    entropy: &mut impl crate::fabric_time::CryptographicEntropySource,
) -> crate::failures::Result<[u8; 32]> {
    let mut seed = [0u8; 32];
    entropy
        .fill_secret(&mut seed)
        .map_err(|error| super::super::invalid(format!("OS CSPRNG failure: {error}")))?;
    Ok(seed)
}

/// Generates a fresh 32-byte Ed25519 signing seed from the OS CSPRNG via
/// [`crate::fabric_time::OperatingSystemEntropySource`].
pub fn generate_ed25519_seed() -> crate::failures::Result<[u8; 32]> {
    generate_ed25519_seed_with(&mut crate::fabric_time::OperatingSystemEntropySource)
}

/// Generates an 8-byte staging nonce using an explicit
/// [`crate::fabric_time::CryptographicEntropySource`] port.
pub fn random_staging_nonce_with(
    entropy: &mut impl crate::fabric_time::CryptographicEntropySource,
) -> crate::failures::Result<[u8; 8]> {
    let mut nonce = [0u8; 8];
    entropy
        .fill_secret(&mut nonce)
        .map_err(|error| super::super::invalid(format!("OS CSPRNG failure: {error}")))?;
    Ok(nonce)
}

/// Generates an 8-byte OS CSPRNG nonce for atomic staging filenames via
/// [`crate::fabric_time::OperatingSystemEntropySource`].
pub fn random_staging_nonce() -> crate::failures::Result<[u8; 8]> {
    random_staging_nonce_with(&mut crate::fabric_time::OperatingSystemEntropySource)
}

/// Parses an Ed25519 32-byte signing seed from either 32 raw bytes or 64 ASCII hex characters.
pub fn parse_ed25519_seed(bytes: &[u8]) -> crate::failures::Result<[u8; 32]> {
    if bytes.len() == 32 {
        let mut seed = [0u8; 32];
        seed.copy_from_slice(bytes);
        return Ok(seed);
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| super::super::invalid("ed25519 signing key must be 32 raw bytes or 64 hex characters"))?;
    let trimmed = text.trim();
    if trimmed.len() != 64 {
        return Err(super::super::invalid("ed25519 signing key must be 32 raw bytes or 64 hex characters"));
    }
    let mut seed = [0u8; 32];
    hex::decode_to_slice(trimmed, &mut seed)
        .map_err(|_| super::super::invalid("ed25519 signing key hex encoding is invalid"))?;
    Ok(seed)
}

/// Parses a comma-separated operator Ed25519 public-key allowlist from
/// `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`.
pub fn parse_trusted_ed25519_public_keys_env(raw: &str) -> crate::failures::Result<Vec<String>> {
    if !u64::try_from(raw.len()).is_ok_and(|len| len <= super::types::TRUSTED_PUBKEYS_MAX_BYTES) {
        return Err(super::super::invalid(format!(
            "{} exceeds 64 KiB bound",
            super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(super::super::invalid(format!(
            "{} must list at least one 64-hex Ed25519 public key",
            super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV
        )));
    }
    let mut candidates = Vec::with_capacity(super::types::MAX_TRUSTED_PUBKEYS);
    for segment in trimmed.split(',') {
        if candidates.len() >= super::types::MAX_TRUSTED_PUBKEYS {
            return Err(super::super::invalid(format!(
                "{} exceeds maximum of {} keys",
                super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV,
                super::types::MAX_TRUSTED_PUBKEYS
            )));
        }
        let candidate = segment.trim();
        if candidate.is_empty() {
            return Err(super::super::invalid(format!(
                "{} contains an empty key entry",
                super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV
            )));
        }
        candidates.push(candidate);
    }
    let keys: Vec<String> = candidates.into_iter().map(str::to_owned).collect();
    let _allowlist = PinnedEd25519Allowlist::from_hex_keys(&keys)?;
    debug_assert!(!keys.is_empty());
    debug_assert!(keys.len() <= super::types::MAX_TRUSTED_PUBKEYS);
    Ok(keys)
}

/// Parses a pinned operator Ed25519 public-key allowlist JSON file
/// (`molten-trusted-source-gate-pubkeys-v1`).
pub fn parse_trusted_ed25519_public_keys_json(bytes: &[u8]) -> crate::failures::Result<Vec<String>> {
    if !u64::try_from(bytes.len()).is_ok_and(|len| len <= super::types::TRUSTED_PUBKEYS_MAX_BYTES) {
        return Err(super::super::invalid("trusted source-gate pubkeys file exceeds 64 KiB bound"));
    }
    let parsed: super::types::TrustedSourceGatePubkeysFile = serde_json::from_slice(bytes)
        .map_err(|error| super::super::invalid(format!("trusted source-gate pubkeys parse failed: {error}")))?;
    if parsed.schema != super::types::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA {
        return Err(super::super::invalid(format!(
            "unsupported trusted source-gate pubkeys schema: expected {}",
            super::types::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA
        )));
    }
    let _allowlist = PinnedEd25519Allowlist::from_hex_keys(&parsed.ed25519_public_keys)?;
    Ok(parsed.ed25519_public_keys)
}

/// Loads a pinned operator Ed25519 public-key allowlist from an absolute, traversal-free,
/// non-symlink regular file on disk (`O_NOFOLLOW`).
pub fn load_trusted_ed25519_public_keys_from_file(path: &std::path::Path) -> crate::failures::Result<Vec<String>> {
    super::verify::validate_clean_absolute_file_path(path, "trusted_source_gate_pubkeys_file")?;
    let parent = path
        .parent()
        .ok_or_else(|| super::super::invalid("trusted_source_gate_pubkeys_file has no parent directory"))?;
    let leaf = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| super::super::invalid("trusted_source_gate_pubkeys_file has no UTF-8 file name"))?;
    let dir =
        super::verify::open_regular_directory(parent, "trusted_source_gate_pubkeys_file parent").map_err(|error| {
            super::super::invalid(format!(
                "failed to open pinned operator trust roots directory for {} (or set {}): {error}",
                path.display(),
                super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV
            ))
        })?;
    let bytes = super::super::measure::read_regular_nofollow(&dir, leaf, super::types::TRUSTED_PUBKEYS_MAX_BYTES)
        .map_err(|error| {
            super::super::invalid(format!(
                "failed to read pinned operator trust roots at {} (or set {}): {error}",
                path.display(),
                super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV
            ))
        })?;
    debug_assert!(!leaf.is_empty());
    debug_assert!(bytes.len() as u64 <= super::types::TRUSTED_PUBKEYS_MAX_BYTES);
    parse_trusted_ed25519_public_keys_json(&bytes)
}

static CAPTURED_TRUSTED_PUBKEYS_ENV: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();

/// Captures the process-boundary `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS` value once from `fn main()`.
pub fn install_captured_trusted_pubkeys_env(raw_env: Option<std::ffi::OsString>) {
    let _installed = CAPTURED_TRUSTED_PUBKEYS_ENV.get_or_init(|| raw_env);
}

/// Loads the operator-pinned Ed25519 public-key allowlist from an explicitly captured
/// `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS` value or `/etc/molten/trusted-source-gate-pubkeys.json`,
/// failing closed if unconfigured or empty.
pub fn load_operator_trusted_ed25519_public_keys_from_env_value(
    raw_env: Option<std::ffi::OsString>,
) -> crate::failures::Result<Vec<String>> {
    load_operator_trusted_ed25519_public_keys_from(
        raw_env,
        std::path::Path::new(super::types::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE),
    )
}

/// Loads the operator-pinned Ed25519 public-key allowlist using the environment value captured at
/// process startup (`install_captured_trusted_pubkeys_env`) or falling back to
/// `/etc/molten/trusted-source-gate-pubkeys.json`.
pub fn load_operator_trusted_ed25519_public_keys() -> crate::failures::Result<Vec<String>> {
    let raw_env = CAPTURED_TRUSTED_PUBKEYS_ENV.get().and_then(Clone::clone);
    load_operator_trusted_ed25519_public_keys_from_env_value(raw_env)
}

pub(in super::super) fn load_operator_trusted_ed25519_public_keys_from(
    env_value: Option<std::ffi::OsString>,
    default_file: &std::path::Path,
) -> crate::failures::Result<Vec<String>> {
    if let Some(raw_os) = env_value {
        let raw = raw_os.into_string().map_err(|_| {
            super::super::invalid(format!("{} must be valid UTF-8", super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV))
        })?;
        return parse_trusted_ed25519_public_keys_env(&raw);
    }
    load_trusted_ed25519_public_keys_from_file(default_file)
}

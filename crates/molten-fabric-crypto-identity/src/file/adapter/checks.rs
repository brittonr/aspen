use super::*;

pub(super) fn decode_key_record(bytes: &[u8]) -> molten_node_host::error::Result<KeyRecord> {
    let bytes: [u8; KEY_RECORD_BYTES] = bytes.try_into().map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("production key record has an invalid length")
    })?;
    if &bytes[..KEY_GENERATION_START] != KEY_RECORD_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness("production key record schema is malformed"));
    }
    let generation_bytes: [u8; KEY_GENERATION_BYTES] = bytes[KEY_GENERATION_START..KEY_SECRET_START]
        .try_into()
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("production key generation is malformed"))?;
    let generation = u64::from_be_bytes(generation_bytes);
    if generation == 0 {
        return Err(molten_node_host::error::Failure::invalid_harness("production key generation must be positive"));
    }
    let secret_bytes: [u8; ED25519_SECRET_BYTES] = bytes[KEY_SECRET_START..]
        .try_into()
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("production secret key bytes are malformed"))?;
    debug_assert!(generation > 0);
    debug_assert_eq!(&bytes[..KEY_GENERATION_START], KEY_RECORD_SCHEMA);
    Ok(KeyRecord {
        generation,
        secret_key: iroh::SecretKey::from_bytes(&secret_bytes),
    })
}

pub(in super::super) fn decode_transport_record(
    bytes: &[u8],
) -> molten_node_host::error::Result<(u64, iroh::SecretKey)> {
    let record = decode_key_record(bytes)?;
    Ok((record.generation, record.secret_key))
}

pub(super) fn decode_secret_hex(secret: &str) -> molten_node_host::error::Result<[u8; ED25519_SECRET_BYTES]> {
    const HEX_CHARS_PER_BYTE: usize = 2;
    const HEX_RADIX: u32 = 16;
    const EXPECTED_HEX_CHARS: usize = ED25519_SECRET_BYTES * HEX_CHARS_PER_BYTE;
    let secret = secret.trim();
    if secret.len() != EXPECTED_HEX_CHARS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "explicit Ed25519 secret must contain exactly {EXPECTED_HEX_CHARS} lowercase hexadecimal characters"
        )));
    }
    let mut bytes = [0u8; ED25519_SECRET_BYTES];
    for (index, slot) in bytes.iter_mut().enumerate() {
        let hex_start = index
            .checked_mul(HEX_CHARS_PER_BYTE)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("secret hex offset overflow"))?;
        let pair = &secret[hex_start..hex_start.saturating_add(HEX_CHARS_PER_BYTE)];
        if !pair.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f')) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "explicit Ed25519 secret must use lowercase hexadecimal characters",
            ));
        }
        *slot = u8::from_str_radix(pair, HEX_RADIX).map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("explicit Ed25519 secret contains malformed hex")
        })?;
    }
    debug_assert_eq!(secret.len(), EXPECTED_HEX_CHARS);
    debug_assert_eq!(bytes.len(), ED25519_SECRET_BYTES);
    Ok(bytes)
}

pub(super) struct CurrentnessEvidenceInput<'a> {
    pub profile_ref: &'a str,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub public_key_ref: &'a str,
    pub backend_ref: &'a str,
}

pub(super) fn currentness_evidence_ref(input: CurrentnessEvidenceInput<'_>) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("crypto-key-currentness-v1", vec![
        molten_preserves_shell::string(input.profile_ref),
        molten_preserves_shell::string(input.purpose.as_str()),
        molten_preserves_shell::u64_value(input.generation),
        molten_preserves_shell::string(input.public_key_ref),
        molten_preserves_shell::string(input.backend_ref),
        molten_preserves_shell::string("current"),
    ]))
}

pub(super) fn permission_status(file: &molten_node_host::node_state::FileHandle) -> KeyPermissionStatus {
    #[cfg(unix)]
    {
        match file.unix_mode() {
            Some(mode) if mode & GROUP_OR_OTHER_PERMISSION_BITS == 0 => KeyPermissionStatus::Restricted,
            Some(_) => KeyPermissionStatus::Unsafe,
            None => KeyPermissionStatus::Unsupported,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        KeyPermissionStatus::Unsupported
    }
}

pub(super) fn require_canonical_domain(
    profile: &Profile,
    supplied: &DomainEnvelope,
) -> molten_node_host::error::Result<()> {
    let rebuilt = signature_domain(profile, &supplied.domain)?;
    if &rebuilt != supplied {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "signature domain does not match its canonical Preserves identity",
        ));
    }
    Ok(())
}

pub(super) fn require_canonical_signature(supplied: &SignatureOutcome) -> molten_node_host::error::Result<()> {
    let signature_bytes = u64::try_from(supplied.signature.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("signature length does not fit u64"))?;
    let signature_ref = molten_preserves_shell::content_ref_from_bytes(&supplied.signature);
    let value = signature_value(&supplied.metadata, &supplied.signature);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    let is_metadata_match =
        supplied.metadata.signature_bytes == signature_bytes && supplied.metadata.signature_ref == signature_ref;
    let is_envelope_match = supplied.value == value && supplied.outcome_ref == outcome_ref;
    if !is_metadata_match || !is_envelope_match {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "signature outcome does not match its canonical Preserves identity",
        ));
    }
    Ok(())
}

pub(super) fn require_restricted_permission(status: KeyPermissionStatus) -> molten_node_host::error::Result<()> {
    match status {
        KeyPermissionStatus::Restricted => Ok(()),
        KeyPermissionStatus::Unsafe => {
            Err(molten_node_host::error::Failure::invalid_harness("production key permissions are not owner-only"))
        }
        KeyPermissionStatus::Unsupported => Err(molten_node_host::error::Failure::invalid_harness(
            "production key permission verification is unavailable",
        )),
    }
}

pub(super) struct LabeledRef<'a> {
    pub label: &'a str,
    pub value: &'a str,
}

pub(super) fn require_blake3_ref(input: LabeledRef<'_>) -> molten_node_host::error::Result<()> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let is_valid = input.value.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LENGTH && hex.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    });
    if is_valid {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("{} ref is malformed", input.label)))
    }
}

pub(super) fn validation_error<T: std::fmt::Debug>(label: &str, issues: &[T]) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation failed: {issues:?}"))
}

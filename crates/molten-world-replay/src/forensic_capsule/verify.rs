const FORENSIC_CAPSULE_ARITY: usize = 13;

/// Deterministically decode and verify a canonical Preserves `replay-complete-forensic-capsule-v1`
/// value, rejecting malformed records, unsupported schemas, secret markers, and SLO breaches
/// fail-closed.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants on any validation violation.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn verify_forensic_capsule_value(
    value: &preserves::IOValue,
) -> Result<super::types::SealedForensicCapsule, super::types::ForensicCapsuleError> {
    let fields = value
        .collect_simple_record(super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL, Some(FORENSIC_CAPSULE_ARITY))
        .ok_or_else(|| {
            super::types::ForensicCapsuleError::MalformedCapsule(String::from(
                "expected 13-field forensic capsule record",
            ))
        })?;

    let schema = read_verified_schema(&fields[0])?;
    let window_ref = read_verified_ref(&fields[1], "window_ref")?;
    let plan_ref = read_verified_ref(&fields[2], "plan_ref")?;
    let unit = validate_redacted_field("redacted_unit_name", &read_str(&fields[3], "redacted_unit_name")?)?;
    let cgroup = validate_redacted_field("redacted_cgroup_class", &read_str(&fields[4], "redacted_cgroup_class")?)?;
    let trigger_class = read_non_empty_str(&fields[5], "trigger_class")?;
    let observed_digest_ref = read_optional_ref(&fields[6], "observed_digest_ref")?;
    let expected_digest_ref = read_optional_ref(&fields[7], "expected_digest_ref")?;
    let revocation_receipt_ref = read_verified_ref(&fields[8], "revocation_receipt_ref")?;
    let replay_boundary_ref = read_verified_ref(&fields[9], "replay_boundary_ref")?;
    let confidentiality_contract_ref = verify_confidentiality_and_slo(&fields[10], &fields[11], &fields[12])?;

    let canonical_bytes = molten_preserves_shell::canonical_bytes(value)
        .map_err(|err| super::types::ForensicCapsuleError::MalformedCapsule(err.to_string()))?;
    let capsule_ref = molten_preserves_shell::canonical_hash(value)
        .map_err(|err| super::types::ForensicCapsuleError::MalformedCapsule(err.to_string()))?;

    Ok(super::types::SealedForensicCapsule {
        schema,
        capsule_ref,
        replay_boundary_ref,
        trigger_window_ref: window_ref,
        plan_ref,
        redacted_unit_name: unit,
        redacted_cgroup_class: cgroup,
        trigger_class,
        observed_digest_ref,
        expected_digest_ref,
        revocation_receipt_ref,
        confidentiality_contract_ref,
        contains_raw_secrets_or_cmdline: false,
        canonical_bytes,
        canonical_value: value.clone(),
    })
}

fn read_verified_schema(
    field: &preserves::Value<preserves::IOValue>,
) -> Result<String, super::types::ForensicCapsuleError> {
    let schema = read_str(field, "schema")?;
    if schema != super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA {
        return Err(super::types::ForensicCapsuleError::UnsupportedSchema(schema));
    }
    Ok(schema)
}

fn read_verified_ref(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<String, super::types::ForensicCapsuleError> {
    let raw = read_str(field, name)?;
    validate_ref(name, &raw)?;
    Ok(raw)
}

fn read_optional_ref(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<Option<String>, super::types::ForensicCapsuleError> {
    let raw = read_str(field, name)?;
    if raw == "none" {
        Ok(None)
    } else {
        validate_ref(name, &raw)?;
        Ok(Some(raw))
    }
}

fn read_non_empty_str(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<String, super::types::ForensicCapsuleError> {
    let value = read_str(field, name)?;
    if value.is_empty() {
        return Err(super::types::ForensicCapsuleError::EmptyField(name));
    }
    Ok(value)
}

fn verify_confidentiality_and_slo(
    contract_field: &preserves::Value<preserves::IOValue>,
    secrets_field: &preserves::Value<preserves::IOValue>,
    latency_field: &preserves::Value<preserves::IOValue>,
) -> Result<String, super::types::ForensicCapsuleError> {
    let confidentiality_contract_ref = read_str(contract_field, "confidentiality_contract_ref")?;
    if confidentiality_contract_ref != super::types::EBPF_CONFIDENTIALITY_CONTRACT_REF {
        return Err(super::types::ForensicCapsuleError::UnsupportedConfidentialityContract(
            confidentiality_contract_ref,
        ));
    }
    let has_secrets = secrets_field.as_boolean().ok_or_else(|| {
        super::types::ForensicCapsuleError::MalformedCapsule(String::from(
            "expected bool for contains_raw_secrets_or_cmdline",
        ))
    })?;
    if has_secrets {
        return Err(super::types::ForensicCapsuleError::SecretLeakDetected("contains_raw_secrets_or_cmdline"));
    }
    let observed_ms = latency_field.as_u64().and_then(Result::ok).ok_or_else(|| {
        super::types::ForensicCapsuleError::MalformedCapsule(String::from("expected u64 for observed_revocation_ms"))
    })?;
    if observed_ms > molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(super::types::ForensicCapsuleError::RevocationSloExceeded {
            observed_ms,
            limit_ms: molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS,
        });
    }
    Ok(confidentiality_contract_ref)
}

pub(super) fn validate_ref(field: &'static str, value: &str) -> Result<(), super::types::ForensicCapsuleError> {
    if molten_preserves_shell::validate_content_ref(value).is_err() {
        return Err(super::types::ForensicCapsuleError::InvalidDigestRef {
            field,
            value: value.to_owned(),
        });
    }
    Ok(())
}

pub(super) fn validate_redacted_field(
    field: &'static str,
    raw: &str,
) -> Result<String, super::types::ForensicCapsuleError> {
    if raw.is_empty() {
        return Err(super::types::ForensicCapsuleError::EmptyField(field));
    }
    const FORBIDDEN_SECRET_MARKERS: &[&str] = &["begin private key", "password=", "secret=", "token=", "bearer "];
    let lower = raw.to_ascii_lowercase();
    let has_secret_marker = FORBIDDEN_SECRET_MARKERS.iter().any(|marker| lower.contains(marker));
    let has_whitespace_break = raw.contains([' ', '\n', '\r']);
    if has_secret_marker || has_whitespace_break {
        return Err(super::types::ForensicCapsuleError::SecretLeakDetected(field));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b'@' | b'\\'))
    {
        return Err(super::types::ForensicCapsuleError::SecretLeakDetected(field));
    }
    Ok(raw.to_owned())
}

fn read_str(
    value: &preserves::Value<preserves::IOValue>,
    field: &'static str,
) -> Result<String, super::types::ForensicCapsuleError> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| super::types::ForensicCapsuleError::MalformedCapsule(format!("expected string for {field}")))
}

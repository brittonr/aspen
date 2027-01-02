const FORENSIC_CAPSULE_ARITY: usize = 13;

/// Deterministically decode and verify a canonical Preserves `replay-complete-forensic-capsule-v1`
/// value, rejecting malformed records, unsupported schemas, secret markers, and SLO breaches
/// fail-closed.
///
/// # Errors
/// Returns exact [`EvidenceBundleError`] variants on any validation violation.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn check_evidence_bundle_value(
    value: &preserves::IOValue,
) -> Result<super::types::SealedEvidenceBundle, super::types::EvidenceBundleError> {
    let fields = value
        .collect_simple_record(super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL, Some(FORENSIC_CAPSULE_ARITY))
        .ok_or_else(|| {
            super::types::EvidenceBundleError::MalformedCapsule(String::from(
                "expected 13-field forensic capsule record",
            ))
        })?;

    let schema = read_verified_schema(&fields[0])?;
    let window_ref = read_verified_ref(&fields[1], "window_ref")?;
    let plan_ref = read_verified_ref(&fields[2], "plan_ref")?;
    let raw_unit = read_str(&fields[3], "redacted_unit_name")?;
    let unit = validate_redacted_field(NamedValue {
        field: "redacted_unit_name",
        value: &raw_unit,
    })?;
    let raw_cgroup = read_str(&fields[4], "redacted_cgroup_class")?;
    let cgroup = validate_redacted_field(NamedValue {
        field: "redacted_cgroup_class",
        value: &raw_cgroup,
    })?;
    let trigger_class = read_non_empty_str(&fields[5], "trigger_class")?;
    let observed_digest_ref = read_optional_ref(&fields[6], "observed_digest_ref")?;
    let expected_digest_ref = read_optional_ref(&fields[7], "expected_digest_ref")?;
    let revocation_receipt_ref = read_verified_ref(&fields[8], "revocation_receipt_ref")?;
    let replay_boundary_ref = read_verified_ref(&fields[9], "replay_boundary_ref")?;
    let confidentiality_contract_ref = check_confidentiality_and_slo(&fields[10], &fields[11], &fields[12])?;

    let canonical_bytes = molten_preserves_shell::canonical_bytes(value)
        .map_err(|err| super::types::EvidenceBundleError::MalformedCapsule(err.to_string()))?;
    let capsule_ref = molten_preserves_shell::canonical_hash(value)
        .map_err(|err| super::types::EvidenceBundleError::MalformedCapsule(err.to_string()))?;

    debug_assert!(!canonical_bytes.is_empty());
    debug_assert!(!capsule_ref.is_empty());
    Ok(super::types::SealedEvidenceBundle {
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
) -> Result<String, super::types::EvidenceBundleError> {
    let schema = read_str(field, "schema")?;
    if schema != super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA {
        return Err(super::types::EvidenceBundleError::UnsupportedSchema(schema));
    }
    Ok(schema)
}

fn read_verified_ref(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<String, super::types::EvidenceBundleError> {
    let raw = read_str(field, name)?;
    validate_ref(NamedValue {
        field: name,
        value: &raw,
    })?;
    Ok(raw)
}

fn read_optional_ref(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<Option<String>, super::types::EvidenceBundleError> {
    let raw = read_str(field, name)?;
    if raw == "none" {
        Ok(None)
    } else {
        validate_ref(NamedValue {
            field: name,
            value: &raw,
        })?;
        Ok(Some(raw))
    }
}

fn read_non_empty_str(
    field: &preserves::Value<preserves::IOValue>,
    name: &'static str,
) -> Result<String, super::types::EvidenceBundleError> {
    let value = read_str(field, name)?;
    if value.is_empty() {
        return Err(super::types::EvidenceBundleError::EmptyField(name));
    }
    Ok(value)
}

fn check_confidentiality_and_slo(
    contract_field: &preserves::Value<preserves::IOValue>,
    secrets_field: &preserves::Value<preserves::IOValue>,
    latency_field: &preserves::Value<preserves::IOValue>,
) -> Result<String, super::types::EvidenceBundleError> {
    let confidentiality_contract_ref = read_str(contract_field, "confidentiality_contract_ref")?;
    if confidentiality_contract_ref != super::types::EBPF_CONFIDENTIALITY_CONTRACT_REF {
        return Err(super::types::EvidenceBundleError::UnsupportedConfidentialityContract(
            confidentiality_contract_ref,
        ));
    }
    let has_secrets = secrets_field.as_boolean().ok_or_else(|| {
        super::types::EvidenceBundleError::MalformedCapsule(String::from(
            "expected bool for contains_raw_secrets_or_cmdline",
        ))
    })?;
    if has_secrets {
        return Err(super::types::EvidenceBundleError::SecretLeakDetected("contains_raw_secrets_or_cmdline"));
    }
    let observed_ms = latency_field.as_u64().and_then(Result::ok).ok_or_else(|| {
        super::types::EvidenceBundleError::MalformedCapsule(String::from("expected u64 for observed_revocation_ms"))
    })?;
    if observed_ms > molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(super::types::EvidenceBundleError::RevocationSloExceeded {
            observed_ms,
            limit_ms: molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS,
        });
    }
    debug_assert!(!has_secrets);
    debug_assert!(observed_ms <= molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS);
    Ok(confidentiality_contract_ref)
}

pub(super) struct NamedValue<'a> {
    pub(super) field: &'static str,
    pub(super) value: &'a str,
}

pub(super) fn validate_ref(named: NamedValue<'_>) -> Result<(), super::types::EvidenceBundleError> {
    if molten_preserves_shell::validate_content_ref(named.value).is_err() {
        return Err(super::types::EvidenceBundleError::InvalidDigestRef {
            field: named.field,
            value: named.value.to_owned(),
        });
    }
    Ok(())
}

pub(super) fn validate_redacted_field(named: NamedValue<'_>) -> Result<String, super::types::EvidenceBundleError> {
    let NamedValue { field, value: raw } = named;
    if raw.is_empty() {
        return Err(super::types::EvidenceBundleError::EmptyField(field));
    }
    const FORBIDDEN_SECRET_MARKERS: &[&str] = &["begin private key", "password=", "secret=", "token=", "bearer "];
    let lower = raw.to_ascii_lowercase();
    let has_secret_marker = FORBIDDEN_SECRET_MARKERS.iter().any(|marker| lower.contains(marker));
    let has_whitespace_break = raw.contains([' ', '\n', '\r']);
    if has_secret_marker || has_whitespace_break {
        return Err(super::types::EvidenceBundleError::SecretLeakDetected(field));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b'@' | b'\\'))
    {
        return Err(super::types::EvidenceBundleError::SecretLeakDetected(field));
    }
    debug_assert!(!raw.is_empty());
    debug_assert!(!has_secret_marker && !has_whitespace_break);
    Ok(raw.to_owned())
}

fn read_str(
    value: &preserves::Value<preserves::IOValue>,
    field: &'static str,
) -> Result<String, super::types::EvidenceBundleError> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| super::types::EvidenceBundleError::MalformedCapsule(format!("expected string for {field}")))
}

use super::*;

/// Public key status. A status that names the resolved key's opaque handle reference uses the v2
/// record and schema; a status without one keeps the v1 record, so its canonical bytes are
/// unchanged.
// r[impl molten.crypto_identity.redaction]
// r[impl molten.crypto_identity.status_handle_reference]
pub fn status(input: &AdapterDiagnosticInput) -> crate::failures::Result<StatusReadback> {
    let status = redact_adapter_status(input).map_err(|issues| validation_error("crypto status", &issues))?;
    let (record, schema) = match status.handle_ref {
        Some(_) => (CRYPTO_STATUS_HANDLE_RECORD, CRYPTO_STATUS_HANDLE_SCHEMA),
        None => (CRYPTO_STATUS_RECORD, CRYPTO_STATUS_SCHEMA),
    };
    let mut fields = vec![
        crate::codec::string(schema),
        field("profile-ref", crate::codec::string(&status.profile_ref)),
        field("purpose", crate::codec::string(status.purpose.as_str())),
        field("generation", optional_u64(status.generation)),
        field("currentness", optional_string(status.currentness.map(KeyCurrentness::as_str))),
        field("permission-status", crate::codec::string(status.permission_status.as_str())),
        field("backend-class", crate::codec::string(status.backend_class.as_str())),
        field("public-key-ref", optional_string(status.public_key_ref.as_deref())),
    ];
    if let Some(handle_ref) = status.handle_ref.as_deref() {
        fields.push(field("handle-ref", crate::codec::string(handle_ref)));
    }
    fields.extend([
        field("receipt-refs", strings_value(status.receipt_refs.iter().map(String::as_str))),
        field("backend-locator-redacted", crate::codec::bool_value(status.has_redacted_backend_locator)),
        field("raw-error-redacted", crate::codec::bool_value(status.has_redacted_error)),
        field("bearer-token-redacted", crate::codec::bool_value(status.has_redacted_bearer_token)),
        checks(&[
            "private-key-excluded",
            "backend-locator-excluded",
            "credentials-excluded",
            "public-status-bounded",
        ]),
    ]);
    let value = crate::codec::record(record, fields);
    let status_ref = crate::codec::canonical_hash(&value)?;
    Ok(StatusReadback {
        status,
        status_ref,
        value,
    })
}

pub fn fabric_crypto_port_descriptors(profile: &Profile) -> Vec<crate::fabric::FabricPortDescriptor> {
    let definitions = [
        (
            FABRIC_CRYPTO_KEY_PORT_ID,
            vec!["generate", "resolve", "public-key", "rotate", "revoke", "status"],
            vec![
                crate::fabric::FabricAuthority::DurableState,
                crate::fabric::FabricAuthority::Time,
                crate::fabric::FabricAuthority::Policy,
            ],
        ),
        (FABRIC_CRYPTO_SIGNATURE_PORT_ID, vec!["sign", "verify"], vec![
            crate::fabric::FabricAuthority::Evidence,
            crate::fabric::FabricAuthority::Policy,
        ]),
    ];
    let mut descriptors = Vec::with_capacity(FABRIC_CRYPTO_PORT_COUNT);
    for (port_id, operations, authorities) in definitions {
        descriptors.push(crate::fabric::FabricPortDescriptor {
            schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
            port_id: port_id.to_string(),
            version: FABRIC_CRYPTO_PORT_VERSION.to_string(),
            class: crate::fabric::FabricPortClass::Authority,
            operation_classes: operations.into_iter().map(str::to_string).collect(),
            input_schema_refs: vec![CRYPTO_OPERATION_SCHEMA.to_string()],
            output_schema_refs: vec![CRYPTO_OUTCOME_SCHEMA.to_string()],
            authority_requirements: authorities,
            resource_requirements: vec![
                crate::fabric::FabricResource::StorageBytes,
                crate::fabric::FabricResource::Memory,
            ],
            determinism: crate::fabric::DeterminismClass::ExternalEffect,
            replay: crate::fabric::ReplayClass::RecordedEffectRequired,
            implementation_profile: profile.profile.profile_id.clone(),
            conformance_refs: vec![profile.admission_ref.clone(), profile.profile.profile_ref.clone()],
            non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
            enabled: true,
        });
    }
    descriptors
}

pub(super) fn issue_label(issue: &CryptoIdentityIssue) -> &'static str {
    match issue {
        CryptoIdentityIssue::PurposeMismatch => "purpose-mismatch",
        CryptoIdentityIssue::PayloadRefMismatch => "payload-ref-mismatch",
        CryptoIdentityIssue::SignerPublicRefMismatch => "signer-public-ref-mismatch",
        CryptoIdentityIssue::VerifierContextMismatch => "verifier-context-mismatch",
        CryptoIdentityIssue::CryptographicVerificationFailed => "cryptographic-verification-failed",
        CryptoIdentityIssue::HandleNotCurrent(_) => "handle-not-current",
        CryptoIdentityIssue::HandleGenerationStale { .. } => "handle-generation-stale",
        CryptoIdentityIssue::SignatureTooLarge { .. } => "signature-size-invalid",
        CryptoIdentityIssue::SignatureMalformed => "signature-malformed",
        _ => "crypto-admission-issue",
    }
}

pub(super) fn validation_error<T: std::fmt::Debug>(label: &str, issues: &[T]) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("{label} validation failed: {issues:?}"))
}

pub(super) fn field(name: &str, value: preserves::IOValue) -> preserves::IOValue {
    crate::codec::record("field", vec![crate::codec::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.into_iter().map(crate::codec::string).collect())
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::sequence(Vec::new()),
        |value| crate::codec::sequence(vec![crate::codec::string(value)]),
    )
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::sequence(Vec::new()),
        |value| crate::codec::sequence(vec![crate::codec::u64_value(value)]),
    )
}

pub(super) fn bytes_value(bytes: &[u8]) -> preserves::IOValue {
    crate::codec::sequence(bytes.iter().map(|byte| crate::codec::u64_value(u64::from(*byte))).collect())
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    strings_value(values.iter().copied())
}

use super::*;

/// Public key status. A status that names the resolved key's opaque handle reference uses the v2
/// record and schema; a status without one keeps the v1 record, so its canonical bytes are
/// unchanged.
// r[impl molten.crypto_identity.redaction]
// r[impl molten.crypto_identity.status_handle_reference]
pub fn status(input: &AdapterDiagnosticInput) -> molten_node_host::error::Result<StatusReadback> {
    let status = redact_adapter_status(input).map_err(|issues| validation_error("crypto status", &issues))?;
    let (record, schema) = match status.handle_ref {
        Some(_) => (CRYPTO_STATUS_HANDLE_RECORD, CRYPTO_STATUS_HANDLE_SCHEMA),
        None => (CRYPTO_STATUS_RECORD, CRYPTO_STATUS_SCHEMA),
    };
    let mut fields = vec![
        molten_preserves_shell::string(schema),
        field("profile-ref", molten_preserves_shell::string(&status.profile_ref)),
        field("purpose", molten_preserves_shell::string(status.purpose.as_str())),
        field("generation", optional_u64(status.generation)),
        field("currentness", optional_string(status.currentness.map(KeyCurrentness::as_str))),
        field("permission-status", molten_preserves_shell::string(status.permission_status.as_str())),
        field("backend-class", molten_preserves_shell::string(status.backend_class.as_str())),
        field("public-key-ref", optional_string(status.public_key_ref.as_deref())),
    ];
    if let Some(handle_ref) = status.handle_ref.as_deref() {
        fields.push(field("handle-ref", molten_preserves_shell::string(handle_ref)));
    }
    fields.extend([
        field("receipt-refs", strings_value(status.receipt_refs.iter().map(String::as_str))),
        field(
            "backend-locator-redacted",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                status.has_redacted_backend_locator,
            )),
        ),
        field(
            "raw-error-redacted",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(status.has_redacted_error)),
        ),
        field(
            "bearer-token-redacted",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                status.has_redacted_bearer_token,
            )),
        ),
        checks(&[
            "private-key-excluded",
            "backend-locator-excluded",
            "credentials-excluded",
            "public-status-bounded",
        ]),
    ]);
    let value = molten_preserves_shell::record(record, fields);
    let status_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!status_ref.is_empty());
    debug_assert_eq!(status.handle_ref.is_some(), record == CRYPTO_STATUS_HANDLE_RECORD);
    Ok(StatusReadback {
        status,
        status_ref,
        value,
    })
}

fn build_port_descriptor(
    profile: &Profile,
    port_id: &str,
    operations: &[&str],
    authorities: Vec<molten_transport_fabric::fabric::FabricAuthority>,
) -> molten_transport_fabric::fabric::FabricPortDescriptor {
    molten_transport_fabric::fabric::FabricPortDescriptor {
        schema: molten_transport_fabric::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: port_id.to_string(),
        version: FABRIC_CRYPTO_PORT_VERSION.to_string(),
        class: molten_transport_fabric::fabric::FabricPortClass::Authority,
        operation_classes: operations.iter().map(|operation| (*operation).to_string()).collect(),
        input_schema_refs: vec![CRYPTO_OPERATION_SCHEMA.to_string()],
        output_schema_refs: vec![CRYPTO_OUTCOME_SCHEMA.to_string()],
        authority_requirements: authorities,
        resource_requirements: vec![
            molten_transport_fabric::fabric::FabricResource::StorageBytes,
            molten_transport_fabric::fabric::FabricResource::Memory,
        ],
        determinism: molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
        replay: molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        implementation_profile: profile.profile.profile_id.clone(),
        conformance_refs: vec![profile.admission_ref.clone(), profile.profile.profile_ref.clone()],
        non_claims: molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

pub fn key_service_port_descriptors(profile: &Profile) -> Vec<molten_transport_fabric::fabric::FabricPortDescriptor> {
    let mut descriptors = Vec::with_capacity(FABRIC_CRYPTO_PORT_COUNT);
    descriptors.push(build_port_descriptor(
        profile,
        FABRIC_CRYPTO_KEY_PORT_ID,
        &["generate", "resolve", "public-key", "rotate", "revoke", "status"],
        vec![
            molten_transport_fabric::fabric::FabricAuthority::DurableState,
            molten_transport_fabric::fabric::FabricAuthority::Time,
            molten_transport_fabric::fabric::FabricAuthority::Policy,
        ],
    ));
    descriptors.push(build_port_descriptor(profile, FABRIC_CRYPTO_SIGNATURE_PORT_ID, &["sign", "verify"], vec![
        molten_transport_fabric::fabric::FabricAuthority::Evidence,
        molten_transport_fabric::fabric::FabricAuthority::Policy,
    ]));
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
        CryptoIdentityIssue::SchemaMismatch(_)
        | CryptoIdentityIssue::EmptyField(_)
        | CryptoIdentityIssue::MalformedToken(_)
        | CryptoIdentityIssue::MalformedRef(_)
        | CryptoIdentityIssue::CollectionLimitExceeded(_)
        | CryptoIdentityIssue::DuplicateValue(_)
        | CryptoIdentityIssue::MissingNonClaim(_)
        | CryptoIdentityIssue::UnsupportedProductionAlgorithm
        | CryptoIdentityIssue::FixtureProfileDeniedInProduction
        | CryptoIdentityIssue::FixtureBackendDeniedInProduction
        | CryptoIdentityIssue::MissingEntropyProfile
        | CryptoIdentityIssue::KeySharingPolicyRequired
        | CryptoIdentityIssue::UnsupportedPurpose(_)
        | CryptoIdentityIssue::UnsupportedBackend(_)
        | CryptoIdentityIssue::ZeroGeneration
        | CryptoIdentityIssue::GenerationNotAdvanced
        | CryptoIdentityIssue::ProfileMismatch
        | CryptoIdentityIssue::DomainVersionMismatch
        | CryptoIdentityIssue::PayloadSchemaMismatch
        | CryptoIdentityIssue::HandleRefStale
        | CryptoIdentityIssue::SecretMaterialExposed
        | CryptoIdentityIssue::BackendUnavailable
        | CryptoIdentityIssue::UnsafePermissions
        | CryptoIdentityIssue::RotationPolicyMismatch
        | CryptoIdentityIssue::RevocationEvidenceRequired
        | CryptoIdentityIssue::DiagnosticSecretLeak => "crypto-admission-issue",
    }
}

pub(super) fn validation_error<T: std::fmt::Debug>(label: &str, issues: &[T]) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation failed: {issues:?}"))
}

pub(super) fn field(name: &str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record("field", vec![molten_preserves_shell::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.into_iter().map(molten_preserves_shell::string).collect())
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::sequence(Vec::new()),
        |value| molten_preserves_shell::sequence(vec![molten_preserves_shell::string(value)]),
    )
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::sequence(Vec::new()),
        |value| molten_preserves_shell::sequence(vec![molten_preserves_shell::u64_value(value)]),
    )
}

pub(super) fn bytes_value(bytes: &[u8]) -> preserves::IOValue {
    molten_preserves_shell::sequence(
        bytes.iter().map(|byte| molten_preserves_shell::u64_value(u64::from(*byte))).collect(),
    )
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    strings_value(values.iter().copied())
}

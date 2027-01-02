use super::*;

// r[impl molten.crypto_identity.adapter_contract]
// r[impl molten.crypto_identity.fixture_profile_boundary]
pub fn profile(profile: &CryptoAdapterProfile) -> molten_node_host::error::Result<Profile> {
    let issues = validate_crypto_profile(profile);
    if !issues.is_empty() {
        return Err(validation_error("crypto adapter profile", &issues));
    }
    let value = molten_preserves_shell::record(CRYPTO_PROFILE_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_ADAPTER_PROFILE_SCHEMA),
        field("profile-id", molten_preserves_shell::string(&profile.profile_id)),
        field("declared-profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("class", molten_preserves_shell::string(profile.class.as_str())),
        field("algorithm", molten_preserves_shell::string(profile.algorithm.as_str())),
        field("backend-classes", strings_value(profile.backend_classes.iter().map(|backend| backend.as_str()))),
        field("allowed-purposes", strings_value(profile.allowed_purposes.iter().map(|purpose| purpose.as_str()))),
        field("entropy-profile-ref", optional_string(profile.entropy_profile_ref.as_deref())),
        field("domain-version", molten_preserves_shell::string(&profile.domain_version)),
        field(
            "allow-key-sharing",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(profile.allow_key_sharing)),
        ),
        field("sharing-policy-ref", optional_string(profile.sharing_policy_ref.as_deref())),
        field("max-signature-bytes", molten_preserves_shell::u64_value(profile.max_signature_bytes)),
        field("non-claims", strings_value(profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "opaque-key-handles-only",
            "private-material-excluded",
            "purpose-and-domain-explicit",
            "fixture-production-boundary-explicit",
        ]),
    ]);
    let admission_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!admission_ref.is_empty());
    debug_assert!(issues.is_empty());
    Ok(Profile {
        profile: profile.clone(),
        admission_ref,
        value,
    })
}

// r[impl molten.crypto_identity.canonical_signature_binding]
// r[impl molten.crypto_identity.purpose_domain_separation]
pub fn signature_domain(
    profile: &Profile,
    domain: &SignatureDomain,
) -> molten_node_host::error::Result<DomainEnvelope> {
    let issues = validate_signature_domain(&profile.profile, domain);
    if !issues.is_empty() {
        return Err(validation_error("signature domain", &issues));
    }
    let value = molten_preserves_shell::record(SIGNATURE_DOMAIN_RECORD, vec![
        molten_preserves_shell::string(SIGNATURE_DOMAIN_SCHEMA),
        field("profile-admission-ref", molten_preserves_shell::string(&profile.admission_ref)),
        field("profile-ref", molten_preserves_shell::string(&profile.profile.profile_ref)),
        field("domain-id", molten_preserves_shell::string(&domain.domain_id)),
        field("domain-version", molten_preserves_shell::string(&domain.domain_version)),
        field("purpose", molten_preserves_shell::string(domain.purpose.as_str())),
        field("payload-schema", molten_preserves_shell::string(&domain.payload_schema)),
        field("canonical-payload-ref", molten_preserves_shell::string(&domain.payload_ref)),
        field("signer-public-ref", molten_preserves_shell::string(&domain.signer_public_ref)),
        field("verifier-context-ref", molten_preserves_shell::string(&domain.verifier_context_ref)),
        checks(&[
            "canonical-preserves-ref-bound",
            "rust-layout-excluded",
            "rendered-output-excluded",
            "transport-frame-excluded",
        ]),
    ]);
    let domain_ref = molten_preserves_shell::canonical_hash(&value)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    debug_assert!(!domain_ref.is_empty());
    debug_assert!(!bytes.is_empty());
    Ok(DomainEnvelope {
        domain: domain.clone(),
        domain_ref,
        value,
        bytes,
    })
}

// r[impl molten.crypto_identity.adapter_contract]
pub fn key_handle(input: KeyHandleInput<'_>) -> molten_node_host::error::Result<KeyHandle> {
    let KeyHandleInput {
        profile,
        purpose,
        generation,
        public_key_ref,
        backend_class,
        backend_ref,
        currentness,
        currentness_evidence_ref,
    } = input;
    let value = molten_preserves_shell::record(CRYPTO_HANDLE_RECORD, vec![
        molten_preserves_shell::string(OPAQUE_KEY_HANDLE_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&profile.profile.profile_ref)),
        field("purpose", molten_preserves_shell::string(purpose.as_str())),
        field("generation", molten_preserves_shell::u64_value(generation)),
        field("public-key-ref", molten_preserves_shell::string(public_key_ref)),
        field("backend-class", molten_preserves_shell::string(backend_class.as_str())),
        field("backend-ref", molten_preserves_shell::string(backend_ref)),
        field("currentness", molten_preserves_shell::string(currentness.as_str())),
        field("currentness-evidence-ref", molten_preserves_shell::string(currentness_evidence_ref)),
        checks(&["opaque-handle", "private-material-excluded", "generation-fenced"]),
    ]);
    let handle_ref = molten_preserves_shell::canonical_hash(&value)?;
    let handle = OpaqueKeyHandle {
        schema: OPAQUE_KEY_HANDLE_SCHEMA.to_string(),
        handle_ref,
        profile_ref: profile.profile.profile_ref.clone(),
        purpose,
        generation,
        public_key_ref: public_key_ref.to_string(),
        backend_class,
        backend_ref: backend_ref.to_string(),
        currentness,
        currentness_evidence_ref: currentness_evidence_ref.to_string(),
        secret_material_exposed: false,
    };
    let request = SignRequest {
        operation_id: "handle-self-check".to_string(),
        profile_ref: handle.profile_ref.clone(),
        handle: handle.clone(),
        domain: SignatureDomain {
            schema: SIGNATURE_DOMAIN_SCHEMA.to_string(),
            domain_id: "handle-self-check".to_string(),
            domain_version: profile.profile.domain_version.clone(),
            purpose,
            payload_schema: "handle-self-check-v1".to_string(),
            payload_ref: currentness_evidence_ref.to_string(),
            signer_public_ref: public_key_ref.to_string(),
            verifier_context_ref: backend_ref.to_string(),
        },
        current_generation: generation,
        current_handle_ref: handle.handle_ref.clone(),
        policy_ref: currentness_evidence_ref.to_string(),
    };
    plan_sign(&profile.profile, &request).map_err(|issues| validation_error("canonical key handle", &issues))?;
    debug_assert!(!handle.secret_material_exposed);
    debug_assert!(!handle.handle_ref.is_empty());
    Ok(KeyHandle { handle, value })
}

// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn signature_outcome(
    profile: &Profile,
    plan: &SignPlan,
    domain: &DomainEnvelope,
    signature: Vec<u8>,
) -> molten_node_host::error::Result<SignatureOutcome> {
    let signature_bytes = u64::try_from(signature.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("signature length does not fit u64"))?;
    if signature_bytes == 0 || signature_bytes > profile.profile.max_signature_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("signature length exceeds admitted profile"));
    }
    let signature_ref = molten_preserves_shell::content_ref_from_bytes(&signature);
    let metadata = SignatureMetadata {
        profile_ref: profile.profile.profile_ref.clone(),
        algorithm: profile.profile.algorithm,
        purpose: plan.purpose,
        generation: plan.generation,
        signer_public_ref: domain.domain.signer_public_ref.clone(),
        domain_ref: domain.domain_ref.clone(),
        payload_ref: domain.domain.payload_ref.clone(),
        verifier_context_ref: domain.domain.verifier_context_ref.clone(),
        signature_ref: signature_ref.clone(),
        signature_bytes,
    };
    let value = signature_value(&metadata, &signature);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!outcome_ref.is_empty());
    debug_assert!(signature_bytes <= profile.profile.max_signature_bytes);
    Ok(SignatureOutcome {
        metadata,
        signature,
        outcome_ref,
        value,
    })
}

// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn verification_outcome(decision: VerificationDecision) -> molten_node_host::error::Result<VerificationOutcome> {
    let value = molten_preserves_shell::record(VERIFICATION_OUTCOME_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_OUTCOME_SCHEMA),
        field("decision", molten_preserves_shell::string(decision.kind.as_str())),
        field("profile-ref", molten_preserves_shell::string(&decision.profile_ref)),
        field("purpose", molten_preserves_shell::string(decision.purpose.as_str())),
        field("payload-ref", molten_preserves_shell::string(&decision.payload_ref)),
        field("signature-ref", molten_preserves_shell::string(&decision.signature_ref)),
        field("issues", strings_value(decision.issues.iter().map(|issue| issue_label(issue)))),
        checks(&[
            "cryptographic-outcome-supplied",
            "purpose-domain-and-payload-compared",
            "verification-grants-no-authority",
        ]),
    ]);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!outcome_ref.is_empty());
    debug_assert!(!decision.profile_ref.is_empty());
    Ok(VerificationOutcome {
        decision,
        outcome_ref,
        value,
    })
}

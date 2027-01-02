use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.crypto_identity.adapter_contract]
// r[impl molten.crypto_identity.fixture_profile_boundary]
pub fn validate_crypto_profile(profile: &CryptoAdapterProfile) -> Vec<CryptoIdentityIssue> {
    let mut issues = required_non_claim_issues(&profile.non_claims);
    if profile.schema != CRYPTO_ADAPTER_PROFILE_SCHEMA {
        issues.push(CryptoIdentityIssue::SchemaMismatch("crypto-adapter-profile"));
    }
    validate_token(crate::shared::FieldTag("profile-id"), &profile.profile_id, &mut issues);
    validate_ref(crate::shared::FieldTag("profile-ref"), &profile.profile_ref, &mut issues);
    validate_token(crate::shared::FieldTag("domain-version"), &profile.domain_version, &mut issues);
    validate_sorted_unique("backend-classes", &profile.backend_classes, &mut issues);
    validate_sorted_unique("allowed-purposes", &profile.allowed_purposes, &mut issues);
    if profile.backend_classes.is_empty() {
        issues.push(CryptoIdentityIssue::CollectionLimitExceeded("backend-classes"));
    }
    if profile.allowed_purposes.is_empty() {
        issues.push(CryptoIdentityIssue::CollectionLimitExceeded("allowed-purposes"));
    }
    if profile.max_signature_bytes == 0 || profile.max_signature_bytes > MAX_SIGNATURE_BYTES {
        issues.push(CryptoIdentityIssue::SignatureTooLarge {
            actual: profile.max_signature_bytes,
            maximum: MAX_SIGNATURE_BYTES,
        });
    }
    match profile.class {
        CryptoProfileClass::Production => validate_production_profile(profile, &mut issues),
        CryptoProfileClass::FixtureSimulation => validate_fixture_profile(profile, &mut issues),
    }
    if profile.allow_key_sharing {
        match profile.sharing_policy_ref.as_deref() {
            Some(policy_ref) => validate_ref(crate::shared::FieldTag("sharing-policy-ref"), policy_ref, &mut issues),
            None => issues.push(CryptoIdentityIssue::KeySharingPolicyRequired),
        }
    } else if let Some(policy_ref) = profile.sharing_policy_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("sharing-policy-ref"), policy_ref, &mut issues);
    }
    debug_assert!(!issues.is_empty() || !profile.backend_classes.is_empty());
    debug_assert!(!issues.is_empty() || profile.max_signature_bytes <= MAX_SIGNATURE_BYTES);
    issues
}

fn validate_production_profile(profile: &CryptoAdapterProfile, issues: &mut impl VecSink<CryptoIdentityIssue>) {
    if profile.algorithm != CryptoAlgorithm::Ed25519Iroh {
        issues.push_item(CryptoIdentityIssue::UnsupportedProductionAlgorithm);
    }
    if profile.backend_classes.iter().any(|backend| !backend.is_production_eligible()) {
        issues.push_item(CryptoIdentityIssue::FixtureBackendDeniedInProduction);
    }
    match profile.entropy_profile_ref.as_deref() {
        Some(entropy_ref) => validate_ref(crate::shared::FieldTag("entropy-profile-ref"), entropy_ref, issues),
        None => issues.push_item(CryptoIdentityIssue::MissingEntropyProfile),
    }
}

fn validate_fixture_profile(profile: &CryptoAdapterProfile, issues: &mut impl VecSink<CryptoIdentityIssue>) {
    if let Some(entropy_ref) = profile.entropy_profile_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("fixture-entropy-profile-ref"), entropy_ref, issues);
    }
}

// r[impl molten.crypto_identity.adapter_contract]
pub fn admit_key_generation(
    profile: &CryptoAdapterProfile,
    request: &KeyGenerationRequest,
) -> Result<KeyGenerationPlan, Vec<CryptoIdentityIssue>> {
    let mut issues = validate_crypto_profile(profile);
    validate_token(crate::shared::FieldTag("generation-operation-id"), &request.operation_id, &mut issues);
    validate_ref(crate::shared::FieldTag("generation-profile-ref"), &request.profile_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("generation-backend-ref"), &request.backend_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("generation-entropy-profile-ref"), &request.entropy_profile_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("generation-policy-ref"), &request.policy_ref, &mut issues);
    if request.profile_ref != profile.profile_ref {
        issues.push(CryptoIdentityIssue::ProfileMismatch);
    }
    if !profile.allowed_purposes.contains(&request.purpose) {
        issues.push(CryptoIdentityIssue::UnsupportedPurpose(request.purpose));
    }
    if !profile.backend_classes.contains(&request.backend_class) {
        issues.push(CryptoIdentityIssue::UnsupportedBackend(request.backend_class));
    }
    if request.backend_class == KeyBackendClass::Tpm2Sealed && request.purpose != KeyPurpose::TransportEndpoint {
        issues.push(CryptoIdentityIssue::UnsupportedPurpose(request.purpose));
    }
    if profile.entropy_profile_ref.as_deref() != Some(request.entropy_profile_ref.as_str()) {
        issues.push(CryptoIdentityIssue::MissingEntropyProfile);
    }
    if request.generation == 0 {
        issues.push(CryptoIdentityIssue::ZeroGeneration);
    }
    if !request.permit_first_boot_generation {
        issues.push(CryptoIdentityIssue::BackendUnavailable);
    }
    if profile.class == CryptoProfileClass::Production && !request.backend_class.is_production_eligible() {
        issues.push(CryptoIdentityIssue::FixtureBackendDeniedInProduction);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(request.profile_ref, profile.profile_ref);
    debug_assert!(request.generation > 0);
    Ok(KeyGenerationPlan {
        request: request.clone(),
        algorithm: profile.algorithm,
        persist_restricted: profile.class == CryptoProfileClass::Production,
        replace_existing: false,
    })
}

// r[impl molten.crypto_identity.purpose_domain_separation]
// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn validate_signature_domain(profile: &CryptoAdapterProfile, domain: &SignatureDomain) -> Vec<CryptoIdentityIssue> {
    let mut issues = validate_crypto_profile(profile);
    if domain.schema != SIGNATURE_DOMAIN_SCHEMA {
        issues.push(CryptoIdentityIssue::SchemaMismatch("signature-domain"));
    }
    validate_token(crate::shared::FieldTag("signature-domain-id"), &domain.domain_id, &mut issues);
    validate_token(crate::shared::FieldTag("signature-domain-version"), &domain.domain_version, &mut issues);
    validate_token(crate::shared::FieldTag("payload-schema"), &domain.payload_schema, &mut issues);
    validate_ref(crate::shared::FieldTag("payload-ref"), &domain.payload_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("signer-public-ref"), &domain.signer_public_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("verifier-context-ref"), &domain.verifier_context_ref, &mut issues);
    if domain.domain_version != profile.domain_version {
        issues.push(CryptoIdentityIssue::DomainVersionMismatch);
    }
    if !profile.allowed_purposes.contains(&domain.purpose) {
        issues.push(CryptoIdentityIssue::UnsupportedPurpose(domain.purpose));
    }
    issues
}

// r[impl molten.crypto_identity.purpose_domain_separation]
// r[impl molten.crypto_identity.rotation_revocation]
pub fn plan_sign(profile: &CryptoAdapterProfile, request: &SignRequest) -> Result<SignPlan, Vec<CryptoIdentityIssue>> {
    let mut issues = validate_signature_domain(profile, &request.domain);
    validate_token(crate::shared::FieldTag("sign-operation-id"), &request.operation_id, &mut issues);
    validate_ref(crate::shared::FieldTag("sign-profile-ref"), &request.profile_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("current-handle-ref"), &request.current_handle_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("sign-policy-ref"), &request.policy_ref, &mut issues);
    validate_handle(profile, &request.handle, &mut issues);
    if request.profile_ref != profile.profile_ref || request.handle.profile_ref != profile.profile_ref {
        issues.push(CryptoIdentityIssue::ProfileMismatch);
    }
    if request.handle.purpose != request.domain.purpose {
        issues.push(CryptoIdentityIssue::PurposeMismatch);
    }
    if request.handle.public_key_ref != request.domain.signer_public_ref {
        issues.push(CryptoIdentityIssue::SignerPublicRefMismatch);
    }
    if request.handle.generation != request.current_generation {
        issues.push(CryptoIdentityIssue::HandleGenerationStale {
            expected: request.current_generation,
            actual: request.handle.generation,
        });
    }
    if request.handle.handle_ref != request.current_handle_ref {
        issues.push(CryptoIdentityIssue::HandleRefStale);
    }
    if !request.handle.currentness.permits_signing() {
        issues.push(CryptoIdentityIssue::HandleNotCurrent(request.handle.currentness));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(request.handle.purpose, request.domain.purpose);
    debug_assert!(request.handle.currentness.permits_signing());
    Ok(SignPlan {
        operation_id: request.operation_id.clone(),
        handle_ref: request.handle.handle_ref.clone(),
        profile_ref: profile.profile_ref.clone(),
        algorithm: profile.algorithm,
        purpose: request.handle.purpose,
        generation: request.handle.generation,
        domain: request.domain.clone(),
        policy_ref: request.policy_ref.clone(),
    })
}

fn validate_handle(profile: &CryptoAdapterProfile, handle: &OpaqueKeyHandle, issues: &mut Vec<CryptoIdentityIssue>) {
    let before = issues.len();
    if handle.schema != OPAQUE_KEY_HANDLE_SCHEMA {
        issues.push(CryptoIdentityIssue::SchemaMismatch("opaque-key-handle"));
    }
    validate_handle_refs(handle, issues);
    if handle.generation == 0 {
        issues.push(CryptoIdentityIssue::ZeroGeneration);
    }
    if !profile.backend_classes.contains(&handle.backend_class) {
        issues.push(CryptoIdentityIssue::UnsupportedBackend(handle.backend_class));
    }
    let is_tpm_non_transport =
        handle.backend_class == KeyBackendClass::Tpm2Sealed && handle.purpose != KeyPurpose::TransportEndpoint;
    if !profile.allowed_purposes.contains(&handle.purpose) || is_tpm_non_transport {
        issues.push(CryptoIdentityIssue::UnsupportedPurpose(handle.purpose));
    }
    if handle.secret_material_exposed {
        issues.push(CryptoIdentityIssue::SecretMaterialExposed);
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || !handle.secret_material_exposed);
}

fn validate_handle_refs(handle: &OpaqueKeyHandle, issues: &mut impl VecSink<CryptoIdentityIssue>) {
    for (field, value) in [
        ("handle-ref", handle.handle_ref.as_str()),
        ("handle-profile-ref", handle.profile_ref.as_str()),
        ("public-key-ref", handle.public_key_ref.as_str()),
        ("backend-ref", handle.backend_ref.as_str()),
        ("currentness-evidence-ref", handle.currentness_evidence_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
}

// r[impl molten.crypto_identity.fixture_profile_boundary]
pub fn admit_profile_for_production(profile: &CryptoAdapterProfile) -> Result<(), Vec<CryptoIdentityIssue>> {
    let mut issues = validate_crypto_profile(profile);
    if profile.class != CryptoProfileClass::Production {
        issues.push(CryptoIdentityIssue::FixtureProfileDeniedInProduction);
    }
    if profile.algorithm != CryptoAlgorithm::Ed25519Iroh {
        issues.push(CryptoIdentityIssue::UnsupportedProductionAlgorithm);
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

pub(super) fn validate_sorted_unique<T: Ord + Copy>(
    field: &'static str,
    values: &[T],
    issues: &mut impl VecSink<CryptoIdentityIssue>,
) {
    if values.len() > MAX_CRYPTO_COLLECTION_ITEMS {
        issues.push_item(CryptoIdentityIssue::CollectionLimitExceeded(field));
    }
    if values.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(CryptoIdentityIssue::DuplicateValue(field));
    }
}

pub(super) fn validate_token(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<CryptoIdentityIssue>,
) {
    if value.is_empty() {
        issues.push_item(CryptoIdentityIssue::EmptyField(field.0));
    } else if value.len() > MAX_CRYPTO_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(CryptoIdentityIssue::MalformedToken(field.0));
    }
}

pub(super) fn validate_ref(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<CryptoIdentityIssue>,
) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(CryptoIdentityIssue::MalformedRef(field.0));
    }
}

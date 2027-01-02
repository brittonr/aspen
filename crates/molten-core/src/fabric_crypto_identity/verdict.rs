use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn evaluate_verification(profile: &CryptoAdapterProfile, request: &VerificationRequest) -> VerificationDecision {
    let mut issues = validate_signature_domain(profile, &request.expected_domain);
    validate_token(crate::shared::FieldTag("verify-operation-id"), &request.operation_id, &mut issues);
    validate_ref(crate::shared::FieldTag("verify-profile-ref"), &request.profile_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("observed-domain-ref"), &request.observed.domain_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("observed-signature-ref"), &request.observed.signature_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("verify-policy-ref"), &request.policy_ref, &mut issues);
    if request.profile_ref != profile.profile_ref || request.observed.profile_ref != profile.profile_ref {
        issues.push(CryptoIdentityIssue::ProfileMismatch);
    }
    if request.observed.algorithm != profile.algorithm {
        issues.push(CryptoIdentityIssue::SignatureMalformed);
    }
    if request.observed.purpose != request.expected_domain.purpose {
        issues.push(CryptoIdentityIssue::PurposeMismatch);
    }
    if request.observed.payload_ref != request.expected_domain.payload_ref {
        issues.push(CryptoIdentityIssue::PayloadRefMismatch);
    }
    if request.observed.signer_public_ref != request.expected_domain.signer_public_ref {
        issues.push(CryptoIdentityIssue::SignerPublicRefMismatch);
    }
    if request.observed.verifier_context_ref != request.expected_domain.verifier_context_ref {
        issues.push(CryptoIdentityIssue::VerifierContextMismatch);
    }
    if request.observed.generation != request.signer_generation {
        issues.push(CryptoIdentityIssue::HandleGenerationStale {
            expected: request.signer_generation,
            actual: request.observed.generation,
        });
    }
    if !request.signer_currentness.permits_verification() {
        issues.push(CryptoIdentityIssue::HandleNotCurrent(request.signer_currentness));
    }
    if request.observed.signature_bytes == 0 || request.observed.signature_bytes > profile.max_signature_bytes {
        issues.push(CryptoIdentityIssue::SignatureTooLarge {
            actual: request.observed.signature_bytes,
            maximum: profile.max_signature_bytes,
        });
    }
    if !request.cryptographic_verification_passed {
        issues.push(CryptoIdentityIssue::CryptographicVerificationFailed);
    }
    let kind = if issues.is_empty() {
        VerificationDecisionKind::Accept
    } else {
        VerificationDecisionKind::Deny
    };
    debug_assert_eq!(kind == VerificationDecisionKind::Accept, issues.is_empty());
    debug_assert!(issues.is_empty() || kind == VerificationDecisionKind::Deny);
    VerificationDecision {
        kind,
        issues,
        profile_ref: profile.profile_ref.clone(),
        purpose: request.expected_domain.purpose,
        payload_ref: request.expected_domain.payload_ref.clone(),
        signature_ref: request.observed.signature_ref.clone(),
    }
}

// r[impl molten.crypto_identity.redaction]
// r[impl molten.crypto_identity.status_handle_reference]
pub fn redact_adapter_status(
    input: &AdapterDiagnosticInput,
) -> Result<RedactedAdapterStatus, Vec<CryptoIdentityIssue>> {
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("status-profile-ref"), &input.profile_ref, &mut issues);
    if let Some(public_key_ref) = input.public_key_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("status-public-key-ref"), public_key_ref, &mut issues);
    }
    if let Some(handle_ref) = input.handle_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("status-handle-ref"), handle_ref, &mut issues);
    }
    if input.receipt_refs.len() > MAX_CRYPTO_COLLECTION_ITEMS {
        issues.push(CryptoIdentityIssue::CollectionLimitExceeded("status-receipt-refs"));
    }
    for receipt_ref in &input.receipt_refs {
        validate_ref(crate::shared::FieldTag("status-receipt-ref"), receipt_ref, &mut issues);
    }
    if input.private_material_present {
        issues.push(CryptoIdentityIssue::DiagnosticSecretLeak);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(!input.private_material_present);
    debug_assert!(input.receipt_refs.len() <= MAX_CRYPTO_COLLECTION_ITEMS);
    Ok(RedactedAdapterStatus {
        profile_ref: input.profile_ref.clone(),
        purpose: input.purpose,
        generation: input.generation,
        currentness: input.currentness,
        permission_status: input.permission_status,
        backend_class: input.backend_class,
        public_key_ref: input.public_key_ref.clone(),
        handle_ref: input.handle_ref.clone(),
        receipt_refs: input.receipt_refs.clone(),
        has_redacted_backend_locator: input.backend_locator.is_some(),
        has_redacted_error: input.raw_error.is_some(),
        has_redacted_bearer_token: input.bearer_token.is_some(),
        denied_private_material: false,
    })
}

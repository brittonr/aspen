use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.crypto_identity.adapter_contract]
// r[verify molten.crypto_identity.fixture_profile_boundary]
#[test]
fn production_profile_requires_ed25519_entropy_and_production_backend() {
    let profile = production_profile();
    assert!(validate_crypto_profile(&profile).is_empty());
    admit_profile_for_production(&profile).expect("production profile admitted");

    let fixture = fixture_profile();
    let denied = admit_profile_for_production(&fixture).expect_err("fixture profile denied in production");
    assert!(denied.contains(&CryptoIdentityIssue::FixtureProfileDeniedInProduction));
    assert!(denied.contains(&CryptoIdentityIssue::UnsupportedProductionAlgorithm));

    let mut unsafe_profile = profile.clone();
    unsafe_profile.backend_classes = vec![KeyBackendClass::InMemoryFixture];
    unsafe_profile.entropy_profile_ref = None;
    let issues = validate_crypto_profile(&unsafe_profile);
    assert!(issues.contains(&CryptoIdentityIssue::FixtureBackendDeniedInProduction));
    assert!(issues.contains(&CryptoIdentityIssue::MissingEntropyProfile));
}

// r[verify molten.crypto_identity.adapter_contract]
#[test]
fn key_generation_is_purpose_backend_entropy_and_policy_bound() {
    let profile = production_profile();
    let request = KeyGenerationRequest {
        operation_id: "first-boot-generation".to_string(),
        profile_ref: profile.profile_ref.clone(),
        purpose: KeyPurpose::TransportEndpoint,
        backend_class: KeyBackendClass::CapabilityFile,
        backend_ref: test_ref("capability-file-backend"),
        entropy_profile_ref: profile.entropy_profile_ref.clone().expect("entropy"),
        generation: GENERATION_ONE,
        policy_ref: test_ref("generation-policy"),
        permit_first_boot_generation: true,
    };
    let plan = admit_key_generation(&profile, &request).expect("generation plan");
    assert!(plan.persist_restricted);
    assert!(!plan.replace_existing);

    let mut denied = request;
    denied.backend_class = KeyBackendClass::InMemoryFixture;
    let issues = admit_key_generation(&profile, &denied).expect_err("fixture backend denied");
    assert!(issues.contains(&CryptoIdentityIssue::UnsupportedBackend(KeyBackendClass::InMemoryFixture)));
}

// r[verify molten.crypto_identity.purpose_domain_separation]
// r[verify molten.crypto_identity.canonical_signature_binding]
#[test]
fn signing_binds_purpose_domain_public_key_payload_and_current_handle() {
    let profile = production_profile();
    let handle = handle(KeyPurpose::FederationOrigin, GENERATION_ONE, KeyCurrentness::Current);
    let request = sign_request(&handle);
    let plan = plan_sign(&profile, &request).expect("sign plan");
    assert_eq!(plan.domain.payload_ref, test_ref("canonical-payload"));
    assert_eq!(plan.purpose, KeyPurpose::FederationOrigin);

    let mut wrong_purpose = request.clone();
    wrong_purpose.domain.purpose = KeyPurpose::Delegation;
    let issues = plan_sign(&profile, &wrong_purpose).expect_err("cross-purpose signing denied");
    assert!(issues.contains(&CryptoIdentityIssue::PurposeMismatch));

    let mut stale = request.clone();
    stale.current_generation = GENERATION_TWO;
    stale.current_handle_ref = test_ref("replacement-handle");
    let issues = plan_sign(&profile, &stale).expect_err("stale handle denied");
    assert!(issues.iter().any(|issue| matches!(issue, CryptoIdentityIssue::HandleGenerationStale { .. })));
    assert!(issues.contains(&CryptoIdentityIssue::HandleRefStale));

    let mut leaked = request;
    leaked.handle.secret_material_exposed = true;
    let issues = plan_sign(&profile, &leaked).expect_err("secret-bearing handle denied");
    assert!(issues.contains(&CryptoIdentityIssue::SecretMaterialExposed));
}

// r[verify molten.crypto_identity.canonical_signature_binding]
#[test]
fn verification_consumes_supplied_crypto_outcome_without_promoting_signature_to_authority() {
    let profile = production_profile();
    let handle = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Current);
    let expected_domain = domain(handle.purpose, &handle.public_key_ref);
    let metadata = SignatureMetadata {
        profile_ref: profile.profile_ref.clone(),
        algorithm: profile.algorithm,
        purpose: handle.purpose,
        generation: handle.generation,
        signer_public_ref: handle.public_key_ref.clone(),
        domain_ref: test_ref("domain-value"),
        payload_ref: expected_domain.payload_ref.clone(),
        verifier_context_ref: expected_domain.verifier_context_ref.clone(),
        signature_ref: test_ref("signature"),
        signature_bytes: ED25519_SIGNATURE_BYTES,
    };
    let request = VerificationRequest {
        operation_id: "verify-operation".to_string(),
        profile_ref: profile.profile_ref.clone(),
        expected_domain: expected_domain.clone(),
        observed: metadata.clone(),
        cryptographic_verification_passed: true,
        signer_currentness: KeyCurrentness::Current,
        signer_generation: GENERATION_ONE,
        policy_ref: test_ref("verify-policy"),
    };
    let accepted = evaluate_verification(&profile, &request);
    assert_eq!(accepted.kind, VerificationDecisionKind::Accept);
    assert!(accepted.issues.is_empty());

    let mut tampered = request.clone();
    tampered.observed.payload_ref = test_ref("tampered-payload");
    tampered.cryptographic_verification_passed = false;
    let denied = evaluate_verification(&profile, &tampered);
    assert_eq!(denied.kind, VerificationDecisionKind::Deny);
    assert!(denied.issues.contains(&CryptoIdentityIssue::PayloadRefMismatch));
    assert!(denied.issues.contains(&CryptoIdentityIssue::CryptographicVerificationFailed));

    let mut revoked = request;
    revoked.signer_currentness = KeyCurrentness::Revoked;
    let denied = evaluate_verification(&profile, &revoked);
    assert!(denied.issues.contains(&CryptoIdentityIssue::HandleNotCurrent(KeyCurrentness::Revoked)));
}

// r[verify molten.crypto_identity.rotation_revocation]
#[test]
fn rotation_advances_generation_and_requires_explicit_overlap_or_revocation() {
    let profile = production_profile();
    let current = handle(KeyPurpose::TransportEndpoint, GENERATION_ONE, KeyCurrentness::Current);
    let request = KeyRotationRequest {
        operation_id: "rotate-transport".to_string(),
        profile_ref: profile.profile_ref.clone(),
        purpose: current.purpose,
        backend_class: current.backend_class,
        backend_ref: current.backend_ref.clone(),
        old_handle_ref: current.handle_ref.clone(),
        old_public_key_ref: current.public_key_ref.clone(),
        old_generation: GENERATION_ONE,
        new_generation: GENERATION_TWO,
        policy_ref: test_ref("rotation-policy"),
        activation_boundary_ref: test_ref("rotation-activation"),
        overlap: RotationOverlapPolicy::None,
        revocation_evidence_ref: Some(test_ref("rotation-revocation")),
    };
    let plan = plan_key_rotation(&profile, &current, &request).expect("rotation plan");
    assert_eq!(plan.old_key_next_currentness, KeyCurrentness::Revoked);
    let next = handle(KeyPurpose::TransportEndpoint, GENERATION_TWO, KeyCurrentness::Current);
    let outcome = complete_key_rotation(&plan, &next).expect("rotation complete");
    assert_eq!(outcome.new_generation, GENERATION_TWO);
    assert_eq!(outcome.old_key_currentness, KeyCurrentness::Revoked);

    let mut no_revocation = request.clone();
    no_revocation.revocation_evidence_ref = None;
    let issues = plan_key_rotation(&profile, &current, &no_revocation).expect_err("missing revocation denied");
    assert!(issues.contains(&CryptoIdentityIssue::RevocationEvidenceRequired));

    let mut stale = request;
    stale.new_generation = GENERATION_ONE;
    let issues = plan_key_rotation(&profile, &current, &stale).expect_err("non-advancing rotation denied");
    assert!(issues.contains(&CryptoIdentityIssue::GenerationNotAdvanced));
}

// r[verify molten.crypto_identity.redaction]
#[test]
fn redaction_keeps_public_status_and_denies_private_material() {
    let profile = production_profile();
    let input = AdapterDiagnosticInput {
        profile_ref: profile.profile_ref,
        purpose: KeyPurpose::Authority,
        generation: Some(GENERATION_ONE),
        currentness: Some(KeyCurrentness::Current),
        permission_status: AdapterPermissionStatus::Restricted,
        backend_class: KeyBackendClass::ManagedSecret,
        public_key_ref: Some(test_ref("authority-public")),
        handle_ref: Some(test_ref("authority-handle")),
        receipt_refs: vec![test_ref("status-receipt")],
        backend_locator: Some("vault://sensitive/path".to_string()),
        raw_error: Some("backend token leaked in raw error".to_string()),
        bearer_token: Some("secret-token".to_string()),
        private_material_present: false,
    };
    let redacted = redact_adapter_status(&input).expect("redacted status");
    assert_eq!(redacted.currentness, Some(KeyCurrentness::Current));
    assert_eq!(redacted.permission_status, AdapterPermissionStatus::Restricted);
    assert!(redacted.has_redacted_backend_locator);
    assert!(redacted.has_redacted_error);
    assert!(redacted.has_redacted_bearer_token);

    let mut leaking = input;
    leaking.private_material_present = true;
    let issues = redact_adapter_status(&leaking).expect_err("private material denied");
    assert!(issues.contains(&CryptoIdentityIssue::DiagnosticSecretLeak));
}

// r[verify molten.crypto_identity.status_handle_reference]
#[test]
fn redacted_status_keeps_the_opaque_handle_ref_and_rejects_non_ref_values() {
    let profile = production_profile();
    let current = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Current);
    let input = AdapterDiagnosticInput {
        profile_ref: profile.profile_ref,
        purpose: current.purpose,
        generation: Some(current.generation),
        currentness: Some(current.currentness),
        permission_status: AdapterPermissionStatus::Restricted,
        backend_class: current.backend_class,
        public_key_ref: Some(current.public_key_ref.clone()),
        handle_ref: Some(current.handle_ref.clone()),
        receipt_refs: Vec::new(),
        backend_locator: None,
        raw_error: None,
        bearer_token: None,
        private_material_present: false,
    };
    let redacted = redact_adapter_status(&input).expect("redacted status");
    assert_eq!(redacted.handle_ref, Some(current.handle_ref));

    let mut raw_handle = input;
    raw_handle.handle_ref = Some("ed25519-secret:0123456789abcdef".to_string());
    let issues = redact_adapter_status(&raw_handle).expect_err("non-ref handle denied");
    assert!(issues.contains(&CryptoIdentityIssue::MalformedRef("status-handle-ref")));
}

// r[verify molten.crypto_identity.overlap_verification_only]
#[test]
fn overlap_key_is_denied_signing_with_typed_currentness_diagnostic() {
    let profile = production_profile();
    let current = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Current);
    plan_sign(&profile, &sign_request(&current)).expect("current generation signs");

    let plan = plan_key_rotation(&profile, &current, &overlap_rotation_request(&profile, &current))
        .expect("verify-only overlap rotation planned");
    assert_eq!(plan.old_key_next_currentness, KeyCurrentness::Overlap);

    let overlap = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, plan.old_key_next_currentness);
    let issues = plan_sign(&profile, &sign_request(&overlap)).expect_err("overlap signing denied");
    assert_eq!(issues, vec![CryptoIdentityIssue::HandleNotCurrent(KeyCurrentness::Overlap)]);
    assert!(!KeyCurrentness::Overlap.permits_signing());
    assert!(KeyCurrentness::Current.permits_signing());
}

// r[verify molten.crypto_identity.overlap_verification_only]
#[test]
fn overlap_key_still_verifies_pre_rotation_signatures() {
    let profile = production_profile();
    let overlap = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Overlap);
    let accepted = evaluate_verification(&profile, &verification_request(&profile, &overlap));
    assert_eq!(accepted.kind, VerificationDecisionKind::Accept);
    assert!(accepted.issues.is_empty());
    assert!(KeyCurrentness::Overlap.permits_verification());

    let superseded = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Superseded);
    let denied = evaluate_verification(&profile, &verification_request(&profile, &superseded));
    assert_eq!(denied.kind, VerificationDecisionKind::Deny);
    assert!(denied.issues.contains(&CryptoIdentityIssue::HandleNotCurrent(KeyCurrentness::Superseded)));
}

// r[verify molten.crypto_identity.overlap_verification_only]
#[test]
fn overlap_key_cannot_start_another_rotation() {
    let profile = production_profile();
    let overlap = handle(KeyPurpose::EvidenceSigning, GENERATION_ONE, KeyCurrentness::Overlap);
    let issues = plan_key_rotation(&profile, &overlap, &overlap_rotation_request(&profile, &overlap))
        .expect_err("overlap key cannot rotate");
    assert!(issues.contains(&CryptoIdentityIssue::HandleNotCurrent(KeyCurrentness::Overlap)));
}

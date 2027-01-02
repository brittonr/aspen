use std::hash::Hasher;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod adoption;
mod laws;
mod spelling;

const SYNTHETIC_REF_CHUNK_HEX_CHARS: usize = 16;
const SYNTHETIC_REF_CHUNK_REPETITIONS: usize = 4;
const GENERATION_ONE: u64 = 1;
const GENERATION_TWO: u64 = 2;
const ED25519_SIGNATURE_BYTES: u64 = 64;

fn test_ref(label: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(label, &mut hasher);
    let digest = hasher.finish();
    let chunk = format!("{digest:0width$x}", width = SYNTHETIC_REF_CHUNK_HEX_CHARS);
    format!("blake3:{}", chunk.repeat(SYNTHETIC_REF_CHUNK_REPETITIONS))
}

fn production_profile() -> CryptoAdapterProfile {
    CryptoAdapterProfile {
        schema: CRYPTO_ADAPTER_PROFILE_SCHEMA.to_string(),
        profile_id: "ed25519-iroh-production-v1".to_string(),
        profile_ref: test_ref("production-profile"),
        class: CryptoProfileClass::Production,
        algorithm: CryptoAlgorithm::Ed25519Iroh,
        backend_classes: vec![KeyBackendClass::CapabilityFile, KeyBackendClass::ManagedSecret],
        allowed_purposes: vec![
            KeyPurpose::TransportEndpoint,
            KeyPurpose::FederationOrigin,
            KeyPurpose::Delegation,
            KeyPurpose::EvidenceSigning,
            KeyPurpose::Authority,
        ],
        entropy_profile_ref: Some(test_ref("os-csprng-entropy")),
        domain_version: "v1".to_string(),
        allow_key_sharing: false,
        sharing_policy_ref: None,
        max_signature_bytes: MAX_SIGNATURE_BYTES,
        non_claims: REQUIRED_CRYPTO_NON_CLAIMS.to_vec(),
    }
}

fn fixture_profile() -> CryptoAdapterProfile {
    CryptoAdapterProfile {
        schema: CRYPTO_ADAPTER_PROFILE_SCHEMA.to_string(),
        profile_id: "blake3-fixture-v1".to_string(),
        profile_ref: test_ref("fixture-profile"),
        class: CryptoProfileClass::FixtureSimulation,
        algorithm: CryptoAlgorithm::Blake3Fixture,
        backend_classes: vec![KeyBackendClass::InMemoryFixture],
        allowed_purposes: vec![KeyPurpose::FederationOrigin],
        entropy_profile_ref: None,
        domain_version: "fixture-v1".to_string(),
        allow_key_sharing: false,
        sharing_policy_ref: None,
        max_signature_bytes: MAX_SIGNATURE_BYTES,
        non_claims: REQUIRED_CRYPTO_NON_CLAIMS.to_vec(),
    }
}

fn handle(purpose: KeyPurpose, generation: u64, currentness: KeyCurrentness) -> OpaqueKeyHandle {
    OpaqueKeyHandle {
        schema: OPAQUE_KEY_HANDLE_SCHEMA.to_string(),
        handle_ref: test_ref(&format!("handle-{}-{generation}", purpose.as_str())),
        profile_ref: test_ref("production-profile"),
        purpose,
        generation,
        public_key_ref: test_ref(&format!("public-{}-{generation}", purpose.as_str())),
        backend_class: KeyBackendClass::CapabilityFile,
        backend_ref: test_ref("capability-file-backend"),
        currentness,
        currentness_evidence_ref: test_ref(&format!("currentness-{generation}")),
        secret_material_exposed: false,
    }
}

fn domain(purpose: KeyPurpose, public_key_ref: &str) -> SignatureDomain {
    SignatureDomain {
        schema: SIGNATURE_DOMAIN_SCHEMA.to_string(),
        domain_id: format!("{}-domain", purpose.as_str()),
        domain_version: "v1".to_string(),
        purpose,
        payload_schema: "canonical-payload-v1".to_string(),
        payload_ref: test_ref("canonical-payload"),
        signer_public_ref: public_key_ref.to_string(),
        verifier_context_ref: test_ref("verifier-context"),
    }
}

fn sign_request(handle: &OpaqueKeyHandle) -> SignRequest {
    SignRequest {
        operation_id: "sign-operation".to_string(),
        profile_ref: handle.profile_ref.clone(),
        handle: handle.clone(),
        domain: domain(handle.purpose, &handle.public_key_ref),
        current_generation: handle.generation,
        current_handle_ref: handle.handle_ref.clone(),
        policy_ref: test_ref("sign-policy"),
    }
}

fn verification_request(profile: &CryptoAdapterProfile, handle: &OpaqueKeyHandle) -> VerificationRequest {
    let expected_domain = domain(handle.purpose, &handle.public_key_ref);
    debug_assert_eq!(expected_domain.purpose, handle.purpose);
    debug_assert_eq!(expected_domain.signer_public_ref, handle.public_key_ref);
    VerificationRequest {
        operation_id: "verify-operation".to_string(),
        profile_ref: profile.profile_ref.clone(),
        expected_domain: expected_domain.clone(),
        observed: SignatureMetadata {
            profile_ref: profile.profile_ref.clone(),
            algorithm: profile.algorithm,
            purpose: handle.purpose,
            generation: handle.generation,
            signer_public_ref: handle.public_key_ref.clone(),
            domain_ref: test_ref("domain-value"),
            payload_ref: expected_domain.payload_ref,
            verifier_context_ref: expected_domain.verifier_context_ref,
            signature_ref: test_ref("signature"),
            signature_bytes: ED25519_SIGNATURE_BYTES,
        },
        cryptographic_verification_passed: true,
        signer_currentness: handle.currentness,
        signer_generation: handle.generation,
        policy_ref: test_ref("verify-policy"),
    }
}

fn overlap_rotation_request(profile: &CryptoAdapterProfile, current: &OpaqueKeyHandle) -> KeyRotationRequest {
    KeyRotationRequest {
        operation_id: "rotate-evidence-signing".to_string(),
        profile_ref: profile.profile_ref.clone(),
        purpose: current.purpose,
        backend_class: current.backend_class,
        backend_ref: current.backend_ref.clone(),
        old_handle_ref: current.handle_ref.clone(),
        old_public_key_ref: current.public_key_ref.clone(),
        old_generation: current.generation,
        new_generation: current.generation + 1,
        policy_ref: test_ref("rotation-policy"),
        activation_boundary_ref: test_ref("rotation-activation"),
        overlap: RotationOverlapPolicy::VerifyOnly,
        revocation_evidence_ref: None,
    }
}

/// Pins the order in which `plan_key_rotation` reports a request that breaks every rotation law.
// r[verify molten.crypto_identity.rotation_revocation]
#[test]
fn rotation_reports_every_broken_law_in_a_fixed_order() {
    let profile = production_profile();
    let current = handle(KeyPurpose::TransportEndpoint, GENERATION_ONE, KeyCurrentness::Current);
    let request = KeyRotationRequest {
        operation_id: String::new(),
        profile_ref: "not-a-ref".to_string(),
        purpose: KeyPurpose::Delegation,
        backend_class: current.backend_class,
        backend_ref: test_ref("other-backend"),
        old_handle_ref: test_ref("other-handle"),
        old_public_key_ref: current.public_key_ref.clone(),
        old_generation: GENERATION_TWO,
        new_generation: GENERATION_TWO,
        policy_ref: test_ref("rotation-policy"),
        activation_boundary_ref: test_ref("rotation-activation"),
        overlap: RotationOverlapPolicy::None,
        revocation_evidence_ref: None,
    };
    let issues = plan_key_rotation(&profile, &current, &request).expect_err("broken rotation denied");
    assert_eq!(issues, vec![
        CryptoIdentityIssue::EmptyField("rotation-operation-id"),
        CryptoIdentityIssue::MalformedRef("rotation-profile-ref"),
        CryptoIdentityIssue::ProfileMismatch,
        CryptoIdentityIssue::PurposeMismatch,
        CryptoIdentityIssue::RotationPolicyMismatch,
        CryptoIdentityIssue::HandleRefStale,
        CryptoIdentityIssue::HandleGenerationStale {
            expected: GENERATION_ONE,
            actual: GENERATION_TWO,
        },
        CryptoIdentityIssue::GenerationNotAdvanced,
        CryptoIdentityIssue::RevocationEvidenceRequired,
    ]);
}

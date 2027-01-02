use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod drift;

const STANDALONE_THRESHOLD_ONE: u16 = 1;
const BLAKE3_REF_PREFIX: &str = "blake3:";
const MOLTEN_CURRENTNESS_PROFILE: &str = "molten-key-currentness.v1";
const MOLTEN_VERIFIER_CONTEXT_PROFILE: &str = "molten-verifier-context.v1";
const STANDALONE_FAILURE_CODE: &str = "molten-supplied-cryptographic-verification-failed";
const AUTHORITY_BOUNDARY: &str = "standalone authentication is diagnostic input only; Molten retains key generation, signing, storage, capability, federation, transport, runtime, evidence, deployment, and release authority";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtifactAuthStatementInput<'a> {
    pub profile: &'a CryptoAdapterProfile,
    pub request: &'a VerificationRequest,
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub currentness_ref: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactAuthObservation<'a> {
    pub profile: &'a CryptoAdapterProfile,
    pub request: &'a VerificationRequest,
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub currentness_ref: &'a str,
    pub standalone_cryptographic: artifact_auth_core::CryptographicObservation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactAuthCompatibility {
    pub case_explained: bool,
    pub preimage_class: String,
    pub identity_drift_explained: bool,
    pub decision_drift: bool,
    pub issue_class: String,
    pub mapped_failure_causes: Vec<String>,
    pub standalone_failure_causes: Vec<String>,
    pub non_claim_drift: bool,
    pub blockers: Vec<String>,
    pub legacy_authoritative: bool,
    pub standalone_authority_admitted: bool,
    pub rollback_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactAuthReport {
    pub legacy: VerificationDecision,
    pub standalone: Option<artifact_auth_core::AuthenticationDecision>,
    pub compatibility: ArtifactAuthCompatibility,
    pub opaque_handle_authority_retained: bool,
    pub backend_authority_retained: bool,
    pub rotation_authority_retained: bool,
    pub authority_boundary: String,
}

// r[impl molten.artifact_auth_adoption.authority]
// r[impl molten.artifact_auth_adoption.cutover]
#[must_use]
pub fn evaluate_artifact_auth_dual_run(observation: &ArtifactAuthObservation<'_>) -> ArtifactAuthReport {
    let legacy = evaluate_verification(observation.profile, observation.request);
    let mapped = map_observation(observation);
    let standalone = mapped
        .as_ref()
        .ok()
        .map(|(policy, scope, evidence)| artifact_auth_core::evaluate_authentication(policy, scope, evidence));
    let mapping_blockers = mapped.err().unwrap_or_default();
    let compatibility = drift::compare_decisions(observation, &legacy, standalone.as_ref(), mapping_blockers);
    ArtifactAuthReport {
        legacy,
        standalone,
        compatibility,
        opaque_handle_authority_retained: true,
        backend_authority_retained: true,
        rotation_authority_retained: true,
        authority_boundary: AUTHORITY_BOUNDARY.to_string(),
    }
}

// r[impl molten.artifact_auth_shell.exact_verification]
/// Map Molten observations to the exact signer-specific standalone statement.
///
/// This pure mapping performs no signing or verification and never consumes the
/// legacy cryptographic decision as standalone proof.
pub fn map_artifact_auth_statement(
    input: &ArtifactAuthStatementInput<'_>,
) -> Result<artifact_auth_core::ArtifactStatement, Vec<String>> {
    let (_, _, statement) = map_statement_and_policy(input)?;
    Ok(statement)
}

fn map_observation(
    observation: &ArtifactAuthObservation<'_>,
) -> Result<
    (
        artifact_auth_core::AuthenticationPolicy,
        artifact_auth_core::AuthenticationScope,
        Vec<artifact_auth_core::SignatureEvidence>,
    ),
    Vec<String>,
> {
    let input = ArtifactAuthStatementInput {
        profile: observation.profile,
        request: observation.request,
        producer_id: observation.producer_id,
        key_id: observation.key_id,
        currentness_ref: observation.currentness_ref,
    };
    let (policy, scope, statement) = map_statement_and_policy(&input)?;
    let evidence = vec![artifact_auth_core::SignatureEvidence {
        statement,
        generation: observation.request.observed.generation,
        cryptographic: observation.standalone_cryptographic.clone(),
    }];
    Ok((policy, scope, evidence))
}

fn map_statement_and_policy(
    input: &ArtifactAuthStatementInput<'_>,
) -> Result<
    (
        artifact_auth_core::AuthenticationPolicy,
        artifact_auth_core::AuthenticationScope,
        artifact_auth_core::ArtifactStatement,
    ),
    Vec<String>,
> {
    let request = input.request;
    let key_identity = artifact_ref(ArtifactRefInput {
        profile: artifact_auth_core::ED25519_PUBLIC_KEY_PROFILE_V1,
        value: &request.observed.signer_public_ref,
        field: "observed.signer_public_ref",
    })?;
    let subject = artifact_ref(ArtifactRefInput {
        profile: &request.expected_domain.payload_schema,
        value: &request.expected_domain.payload_ref,
        field: "expected_domain.payload_ref",
    })?;
    let verifier_context = artifact_ref(ArtifactRefInput {
        profile: MOLTEN_VERIFIER_CONTEXT_PROFILE,
        value: &request.expected_domain.verifier_context_ref,
        field: "expected_domain.verifier_context_ref",
    })?;
    let currentness_ref = artifact_ref(ArtifactRefInput {
        profile: MOLTEN_CURRENTNESS_PROFILE,
        value: input.currentness_ref,
        field: "currentness_ref",
    })?;
    if input.profile.algorithm != CryptoAlgorithm::Ed25519Iroh {
        return Err(vec!["unsupported-production-algorithm".to_string()]);
    }
    let scope = artifact_auth_core::AuthenticationScope {
        domain: request.expected_domain.domain_id.clone(),
        purpose: request.expected_domain.purpose.as_str().to_string(),
        profile_id: input.profile.profile_id.clone(),
        subject,
        parents: Vec::new(),
        verifier_context,
    };
    let statement = artifact_auth_core::ArtifactStatement {
        schema: artifact_auth_core::STATEMENT_SCHEMA_V1.to_string(),
        scope: scope.clone(),
        producer_id: input.producer_id.to_string(),
        key_id: input.key_id.to_string(),
        key_identity: key_identity.clone(),
    };
    let policy = artifact_auth_core::AuthenticationPolicy {
        schema: artifact_auth_core::POLICY_SCHEMA_V1.to_string(),
        profile_id: input.profile.profile_id.clone(),
        threshold: STANDALONE_THRESHOLD_ONE,
        trusted_keys: vec![artifact_auth_core::TrustedKeyObservation {
            producer_id: input.producer_id.to_string(),
            key_id: input.key_id.to_string(),
            key_identity,
            allowed_purposes: vec![request.expected_domain.purpose.as_str().to_string()],
            generation: request.signer_generation,
            currentness: map_currentness(request.signer_currentness),
            currentness_ref,
        }],
    };
    debug_assert_eq!(policy.threshold, STANDALONE_THRESHOLD_ONE);
    debug_assert_eq!(statement.scope, scope);
    Ok((policy, scope, statement))
}

struct ArtifactRefInput<'a> {
    profile: &'a str,
    value: &'a str,
    field: &'a str,
}

// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
fn artifact_ref(input: ArtifactRefInput<'_>) -> Result<artifact_auth_core::ArtifactRef, Vec<String>> {
    let digest_hex =
        input.value.strip_prefix(BLAKE3_REF_PREFIX).filter(|_| crate::fabric::valid_blake3_ref(input.value));
    let Some(digest_hex) = digest_hex else {
        return Err(vec![format!("{}:expected-blake3-ref", input.field)]);
    };
    Ok(artifact_auth_core::ArtifactRef {
        profile: input.profile.to_string(),
        algorithm: artifact_auth_core::ALGORITHM_BLAKE3.to_string(),
        digest_hex: digest_hex.to_string(),
    })
}

const fn map_currentness(currentness: KeyCurrentness) -> artifact_auth_core::KeyCurrentness {
    match currentness {
        KeyCurrentness::Current => artifact_auth_core::KeyCurrentness::Current,
        KeyCurrentness::Overlap => artifact_auth_core::KeyCurrentness::VerificationOverlap,
        KeyCurrentness::Superseded => artifact_auth_core::KeyCurrentness::Superseded,
        KeyCurrentness::Revoked => artifact_auth_core::KeyCurrentness::Revoked,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum VerificationVerdict {
    Unverified,
    Verified,
}

pub fn standalone_observation(
    key_ref: &str,
    outcome: VerificationVerdict,
) -> Result<artifact_auth_core::CryptographicObservation, String> {
    let is_verified = match outcome {
        VerificationVerdict::Unverified => false,
        VerificationVerdict::Verified => true,
    };
    let key_identity = artifact_ref(ArtifactRefInput {
        profile: artifact_auth_core::ED25519_PUBLIC_KEY_PROFILE_V1,
        value: key_ref,
        field: "key_ref",
    })
    .map_err(|issues| issues.join(","))?;
    Ok(artifact_auth_core::CryptographicObservation {
        algorithm: artifact_auth_core::ALGORITHM_ED25519.to_string(),
        key_identity,
        verified: is_verified,
        failure_code: (!is_verified).then(|| STANDALONE_FAILURE_CODE.to_string()),
    })
}

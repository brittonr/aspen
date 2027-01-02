use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const PREIMAGE_CLASS: &str = "distinct-canonical-preimages";
const ISSUE_CLASS_PARITY: &str = "no-issues";
const ISSUE_CLASS_MAPPED_REJECTION: &str = "consumer-specific-taxonomy";

pub(super) fn compare_decisions(
    observation: &ArtifactAuthObservation<'_>,
    legacy: &VerificationDecision,
    standalone: Option<&artifact_auth_core::AuthenticationDecision>,
    mut blockers: Vec<String>,
) -> ArtifactAuthCompatibility {
    let causes = legacy_failure_causes(observation.profile, observation.request);
    let standalone_causes = standalone.map_or_else(alloc::collections::BTreeSet::new, standalone_failure_causes);
    let is_legacy_passed = legacy.kind == VerificationDecisionKind::Accept;
    let is_standalone_passed = standalone.is_some_and(|decision| decision.passed);
    let is_decision_drift = standalone.is_some() && is_legacy_passed != is_standalone_passed;
    if standalone.is_none() {
        blockers.push("standalone-evaluation-unavailable".to_string());
    }
    if is_decision_drift {
        blockers.push("decision-drift".to_string());
    }
    if !is_legacy_passed && !is_standalone_passed && causes.is_empty() {
        blockers.push("unclassified-rejection".to_string());
    }
    if !is_legacy_passed && !is_standalone_passed && causes.is_disjoint(&standalone_causes) {
        blockers.push("unrelated-rejection-causes".to_string());
    }
    let is_identity_drift_explained = observation
        .request
        .observed
        .signer_public_ref
        .strip_prefix(BLAKE3_REF_PREFIX)
        .is_some_and(|digest| observation.standalone_cryptographic.key_identity.digest_hex == digest);
    if !is_identity_drift_explained {
        blockers.push("identity-drift".to_string());
    }
    let is_non_claim_drift =
        standalone.is_none_or(|decision| decision.non_claims != artifact_auth_core::required_non_claims());
    if is_non_claim_drift {
        blockers.push("non-claim-drift".to_string());
    }
    blockers.sort();
    blockers.dedup();
    let issue_class = if is_legacy_passed && is_standalone_passed {
        ISSUE_CLASS_PARITY
    } else {
        ISSUE_CLASS_MAPPED_REJECTION
    };
    debug_assert!(standalone.is_some() || !blockers.is_empty());
    debug_assert!(!is_decision_drift || !blockers.is_empty());
    ArtifactAuthCompatibility {
        case_explained: blockers.is_empty(),
        preimage_class: PREIMAGE_CLASS.to_string(),
        identity_drift_explained: is_identity_drift_explained,
        decision_drift: is_decision_drift,
        issue_class: issue_class.to_string(),
        mapped_failure_causes: causes.into_iter().collect(),
        standalone_failure_causes: standalone_causes.into_iter().collect(),
        non_claim_drift: is_non_claim_drift,
        blockers,
        legacy_authoritative: true,
        standalone_authority_admitted: false,
        rollback_available: true,
    }
}

fn legacy_failure_causes(
    profile: &CryptoAdapterProfile,
    request: &VerificationRequest,
) -> alloc::collections::BTreeSet<String> {
    let decision = evaluate_verification(profile, request);
    decision.issues.iter().map(issue_class).map(str::to_string).collect()
}

fn standalone_failure_causes(
    decision: &artifact_auth_core::AuthenticationDecision,
) -> alloc::collections::BTreeSet<String> {
    decision.issues.iter().map(|issue| standalone_issue_class(&issue.code)).collect()
}

fn standalone_issue_class(issue_code: &str) -> String {
    if issue_code.contains("crypto") || issue_code.contains("signature") || issue_code.contains("ed25519") {
        return "signature".to_string();
    }
    if issue_code.contains("current") || issue_code.contains("revoked") || issue_code.contains("superseded") {
        return "currentness".to_string();
    }
    if issue_code.contains("generation") {
        return "generation".to_string();
    }
    if issue_code.contains("identity") || issue_code.contains("key") {
        return "signer-identity".to_string();
    }
    "standalone-policy".to_string()
}

fn issue_class(issue: &CryptoIdentityIssue) -> &'static str {
    match issue {
        CryptoIdentityIssue::PurposeMismatch | CryptoIdentityIssue::UnsupportedPurpose(_) => "purpose",
        CryptoIdentityIssue::PayloadRefMismatch | CryptoIdentityIssue::PayloadSchemaMismatch => "payload",
        CryptoIdentityIssue::SignerPublicRefMismatch => "signer-identity",
        CryptoIdentityIssue::VerifierContextMismatch => "verifier-context",
        CryptoIdentityIssue::HandleGenerationStale { .. } => "generation",
        CryptoIdentityIssue::HandleNotCurrent(_) => "currentness",
        CryptoIdentityIssue::CryptographicVerificationFailed | CryptoIdentityIssue::SignatureMalformed => "signature",
        CryptoIdentityIssue::SignatureTooLarge { .. } => "signature-size",
        CryptoIdentityIssue::ProfileMismatch => "profile",
        CryptoIdentityIssue::DomainVersionMismatch => "domain",
        _ => "consumer-policy",
    }
}

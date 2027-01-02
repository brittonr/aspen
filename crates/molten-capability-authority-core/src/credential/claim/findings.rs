//! Diagnostics of claim admission, downstream claim use, and peer claim reports.

use super::records::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Why a claim's admission must deny, unsorted; empty when every proof path is present.
pub(super) fn admission_diagnostics<V>(input: &AdmissionInput<V>, selector_ref: &str) -> Result<Vec<String>> {
    let request = super::grant_request(RequestInput {
        holder_ref: &input.claim.holder_ref,
        session_ref: &input.claim.session_ref,
        context_ref: &input.claim.context_ref,
        selector_ref,
        claim_kind: &input.claim.claim_kind,
        at_tick: input.at_tick,
        policy_refs: &input.local_policy_refs,
        resource_refs: &input.local_resource_refs,
    })?;
    let is_request_mismatched = input.claim.holder_ref != request.holder_ref
        || input.claim.session_ref != request.session_ref
        || input.claim.context_ref != request.context_ref
        || input.claim.subject_selector_ref != request.resource_ref
        || request.ability != CLAIM_ATTEST_ABILITY
        || request.scope != input.claim.claim_kind;
    let mut diagnostics = Vec::new();
    diagnostics.extend(grant_path_diagnostic(input));
    diagnostics.extend(failed_findings(proof_checks(input)));
    diagnostics.extend(failed_findings([(is_request_mismatched, "claim-capability-request-mismatch")]));
    validate_admission_refs(input)?;
    debug_assert_eq!(request.ability, CLAIM_ATTEST_ABILITY);
    debug_assert!(!selector_ref.is_empty());
    Ok(diagnostics)
}

fn grant_path_diagnostic<V>(input: &AdmissionInput<V>) -> Option<String> {
    let diagnostic = match input.capability_admission.as_ref() {
        Some(admission) if admission.decision == DECISION_PASS => {
            admission.admitted_token_refs.is_empty().then_some("claim-capability-admission-has-no-token")?
        }
        Some(_) => "claim-capability-admission-denied",
        None => "missing-claim-capability-admission",
    };
    Some(String::from(diagnostic))
}

fn proof_checks<V>(input: &AdmissionInput<V>) -> [(bool, &'static str); 10] {
    let is_unproven = input.capability_admission.is_none();
    let is_missing_ucan_or_basalt = input.ucan_verification_refs.is_empty() || input.basalt_enforcement_refs.is_empty();
    debug_assert_eq!(is_unproven, input.capability_admission.is_none());
    debug_assert!(!input.claim.issuer_ref.is_empty());
    [
        (
            is_broad_selector(&input.selector) && input.selector.caveats.is_empty(),
            "broad-selector-without-visible-attenuation",
        ),
        (input.ucan_verification_refs.is_empty(), "missing-ucan-verification-receipt"),
        (input.basalt_enforcement_refs.is_empty(), "missing-basalt-enforcement-receipt"),
        (input.local_policy_refs.is_empty(), "missing-local-claim-policy"),
        (input.local_resource_refs.is_empty(), "missing-local-claim-resource"),
        (input.freshness_refs.is_empty(), "missing-claim-freshness"),
        (input.revocation_refs.contains(&input.claim.issuer_ref), "claim-issuer-revoked"),
        (
            !input.transport_observation_refs.is_empty() && is_unproven,
            "transport-evidence-is-not-claim-authority",
        ),
        (
            !input.registry_discovery_refs.is_empty() && is_unproven,
            "registry-discovery-is-not-claim-authority",
        ),
        (
            !input.local_fixture_grant_refs.is_empty() && is_missing_ucan_or_basalt,
            "local-fixture-grant-cannot-satisfy-ucan-basalt-claim",
        ),
    ]
}

fn validate_admission_refs<V>(input: &AdmissionInput<V>) -> Result<()> {
    validate_refs(&input.ucan_verification_refs, "claim UCAN verification ref")?;
    validate_refs(&input.basalt_enforcement_refs, "claim Basalt enforcement ref")?;
    validate_refs(&input.freshness_refs, "claim freshness ref")?;
    validate_refs(&input.revocation_refs, "claim revocation ref")?;
    validate_refs(&input.peer_context_refs, "claim peer context ref")?;
    validate_refs(&input.transport_observation_refs, "claim transport observation ref")?;
    validate_refs(&input.registry_discovery_refs, "claim registry discovery ref")?;
    validate_refs(&input.local_fixture_grant_refs, "claim local fixture grant ref")
}

/// Why a downstream subsystem may not consume the admitted claim, unsorted.
pub(super) fn use_diagnostics(input: &UseInput) -> Vec<String> {
    let is_kind_named = super::admission_names_kind(&input.admission.value, &input.required_claim_kind);
    failed_findings([
        (input.admission.decision != DECISION_PASS, "claim-admission-not-pass"),
        (input.admission.selector_ref != input.required_selector_ref, "claim-selector-mismatch"),
        (!is_kind_named, "claim-kind-mismatch"),
        (input.policy_refs.is_empty(), "missing-subsystem-claim-policy"),
        (input.resource_refs.is_empty(), "missing-subsystem-claim-resource"),
    ])
    .collect()
}

/// What a peer report lacks to carry claim authority, unsorted.
pub(super) fn peer_diagnostics<V>(input: &PeerDiagnosticInput<V>) -> Vec<String> {
    let admission_finding = match input.claim_admission.as_ref() {
        Some(admission) if admission.decision != DECISION_PASS => Some("peer-claim-admission-denied"),
        Some(admission) if admission.selector_ref != input.selector_ref => Some("peer-claim-selector-mismatch"),
        Some(_) => None,
        None => Some("peer-claim-authority-missing-capability-ucan-basalt-proof"),
    };
    failed_findings([
        (input.bootstrap_ref.is_none(), "peer-bootstrap-missing"),
        (input.session_ref.is_none(), "peer-session-missing"),
        (!input.transport_refs.is_empty(), "peer-transport-observed-context-only"),
    ])
    .chain(admission_finding.map(String::from))
    .collect()
}

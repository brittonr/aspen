//! Capability-token admission diagnostics and UCAN verification checks.

use super::support::test_ref;
use super::support::test_refs;
use crate::capability::tokens::CapabilityProofset;
use crate::capability::tokens::CapabilityRequest;
use crate::capability::tokens::CapabilityToken;
use crate::capability::tokens::UcanVerificationChecks;
use crate::capability::tokens::UcanVerificationInput;
use crate::capability::tokens::proofset_boundary_diagnostics;
use crate::capability::tokens::token_diagnostics;
use crate::capability::tokens::ucan_verification_diagnostics;
use crate::capability::tokens::validate_request_refs;
use crate::capability::tokens::validate_ucan_verification_input;

const VALID_TICK: u64 = 8;

fn token() -> CapabilityToken {
    CapabilityToken {
        token_kind: "write-token".to_string(),
        issuer_ref: test_ref("issuer"),
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        resource_ref: test_ref("resource"),
        ability: "publish".to_string(),
        scope: "topic:alerts".to_string(),
        attenuation: "attenuated".to_string(),
        caveats: Vec::new(),
        expires_at_tick: VALID_TICK,
        revoked_refs: Vec::new(),
        policy_refs: test_refs("policy"),
        resource_refs: test_refs("resource-policy"),
        delegation_refs: test_refs("delegation"),
        evidence_refs: test_refs("token-evidence"),
    }
}

fn proofset() -> CapabilityProofset {
    CapabilityProofset {
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        tokens: vec![token()],
        policy_refs: test_refs("policy"),
        resource_refs: test_refs("resource-policy"),
        revocation_refs: Vec::new(),
        evidence_refs: test_refs("evidence"),
    }
}

fn request(at_tick: u64) -> CapabilityRequest {
    CapabilityRequest {
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        resource_ref: test_ref("resource"),
        ability: "publish".to_string(),
        scope: "topic:alerts".to_string(),
        at_tick,
        required_policy_refs: test_refs("policy"),
        required_resource_refs: test_refs("resource-policy"),
        required_token_kind: Some("write-token".to_string()),
        caveat_context: Vec::new(),
    }
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn matching_token_and_proofset_produce_no_diagnostics() {
    let proofset = proofset();
    assert!(validate_request_refs(&request(VALID_TICK)).is_ok());
    assert!(proofset_boundary_diagnostics(&proofset, &request(VALID_TICK)).is_empty());
    assert!(token_diagnostics(&proofset.tokens[0], &proofset, &request(VALID_TICK)).is_empty());
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn token_diagnostics_report_every_failure_in_check_order() {
    let mut proofset = proofset();
    proofset.revocation_refs = vec![test_ref("issuer"), test_ref("delegation")];
    let token = CapabilityToken {
        holder_ref: test_ref("other-holder"),
        scope: "*".to_string(),
        attenuation: "broad".to_string(),
        caveats: vec!["mfa".to_string()],
        ..token()
    };
    let diagnostics = token_diagnostics(&token, &proofset, &request(VALID_TICK + 1));
    let expected = [
        format!("holder mismatch expected {} actual {}", test_ref("holder"), test_ref("other-holder")),
        "over-broad scope lacks attenuation".to_string(),
        "capability token expired".to_string(),
        "issuer revoked".to_string(),
        "delegation revoked".to_string(),
        "caveat unsatisfied mfa".to_string(),
    ];
    assert_eq!(diagnostics, expected);
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn proofset_boundary_reports_binding_and_missing_policy() {
    let mut proofset = proofset();
    proofset.session_ref = test_ref("other-session");
    proofset.policy_refs.clear();
    let diagnostics = proofset_boundary_diagnostics(&proofset, &request(VALID_TICK));
    assert_eq!(diagnostics, [
        format!("proofset session mismatch expected {} actual {}", test_ref("session"), test_ref("other-session")),
        format!("missing policy ref {}", test_ref("policy")),
    ]);
    let mut bad_request = request(VALID_TICK);
    bad_request.resource_ref = "resource".to_string();
    let error = validate_request_refs(&bad_request).expect_err("non-canonical resource");
    assert_eq!(error.to_string(), "content ref must start with blake3:, got resource");
}

fn ucan_input(checks: UcanVerificationChecks) -> UcanVerificationInput {
    UcanVerificationInput {
        compact_token_ref: test_ref("compact-token"),
        proofset_ref: test_ref("proofset"),
        proof_refs: test_refs("proof"),
        verification_key_refs: test_refs("key"),
        caveat_decision_refs: test_refs("caveat"),
        revocation_fact_refs: test_refs("revocation"),
        replay_fact_refs: test_refs("replay"),
        derived_grant_refs: test_refs("derived-grant"),
        request_ref: test_ref("request"),
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        resource_ref: test_ref("resource"),
        ability: "publish".to_string(),
        scope: "topic:alerts".to_string(),
        checks,
    }
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn ucan_diagnostics_list_failed_checks_then_missing_evidence() {
    assert!(ucan_verification_diagnostics(&ucan_input(UcanVerificationChecks::all_pass())).is_empty());
    let checks = UcanVerificationChecks {
        signature_valid: false,
        replay_fresh: false,
        ..UcanVerificationChecks::all_pass()
    };
    let mut input = ucan_input(checks);
    input.proof_refs.clear();
    input.derived_grant_refs.clear();
    assert_eq!(ucan_verification_diagnostics(&input), [
        "UCAN signature-valid check failed",
        "UCAN replay-fresh check failed",
        "UCAN proof refs are required",
        "UCAN derived grant refs are required",
    ]);
    input.replay_fact_refs = vec!["blake3:XYZ".to_string()];
    let error = validate_ucan_verification_input(&input).expect_err("bad replay ref");
    assert_eq!(error.to_string(), "content ref must be blake3:<64 lowercase hex chars>, got blake3:XYZ");
}

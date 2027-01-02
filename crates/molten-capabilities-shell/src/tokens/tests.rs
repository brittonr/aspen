use super::*;

const VALID_TICK: u64 = 8;
const EXPIRED_TICK: u64 = 9;

#[test]
fn capability_admission_accepts_scoped_token() {
    let proofset = proofset(token(
        TokenSpec {
            kind: "write-token",
            ability: "publish",
            scope: "topic:alerts",
        },
        VALID_TICK,
    ));
    let receipt = admit_capability(
        &proofset,
        &request(
            RequestSpec {
                ability: "publish",
                scope: "topic:alerts",
            },
            VALID_TICK,
        ),
    )
    .expect("admission");
    assert_eq!(receipt.decision, "pass");
    assert!(receipt.diagnostics.is_empty());
    assert_eq!(receipt.receipt_ref, molten_preserves_shell::canonical_hash(&receipt.value).expect("hash"));
    assert!(grant_taxonomy().contains(&"handoff-bundle"));
}

#[test]
fn capability_admission_denies_wrong_holder_expiry_and_missing_caveat() {
    let mut proofset = proofset(token(
        TokenSpec {
            kind: "write-token",
            ability: "publish",
            scope: "topic:alerts",
        },
        VALID_TICK,
    ));
    proofset.tokens[0].holder_ref = test_ref("other-holder");
    proofset.tokens[0].caveats = vec!["mfa".to_string()];
    let receipt = admit_capability(
        &proofset,
        &request(
            RequestSpec {
                ability: "publish",
                scope: "topic:alerts",
            },
            EXPIRED_TICK,
        ),
    )
    .expect("admission");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("holder mismatch")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("expired")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("caveat unsatisfied")));
}

#[test]
fn ucan_verification_receipt_binds_request_and_derived_grants() {
    let input = ucan_input(UcanVerificationChecks::all_pass());
    let receipt = ucan_verification_receipt(&input).expect("UCAN verification receipt");
    assert_eq!(receipt.decision, "pass");
    assert!(receipt.diagnostics.is_empty());
    assert_eq!(receipt.receipt_ref, molten_preserves_shell::canonical_hash(&receipt.value).expect("hash"));
    let parsed = parse_ucan_verification_receipt_value(&receipt.value).expect("parse UCAN receipt");
    assert_eq!(parsed.request_ref, input.request_ref);
    assert_eq!(parsed.proof_refs, input.proof_refs);
    assert_eq!(parsed.derived_grant_refs, input.derived_grant_refs);
}

#[test]
fn ucan_verification_receipt_denies_invalid_signature_holder_replay_and_missing_proofs() {
    let mut checks = UcanVerificationChecks::all_pass();
    checks.signature_valid = false;
    checks.holder_matches = false;
    checks.replay_fresh = false;
    let mut input = ucan_input(checks);
    input.proof_refs.clear();
    let receipt = ucan_verification_receipt(&input).expect("UCAN denial receipt");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("signature-valid")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("holder-bound")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("replay-fresh")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("proof refs are required")));
}

#[test]
fn imported_token_is_not_operation_authority() {
    let denial = imported_token_authority_denial(ImportedTokenDenialInput {
        token_ref: &test_ref("token"),
        operation: "node-control",
    })
    .expect("denial");
    assert_eq!(denial.decision, "deny");
    assert!(denial.diagnostics[0].contains("evidence-only"));
}

fn ucan_input(checks: UcanVerificationChecks) -> UcanVerificationInput {
    UcanVerificationInput {
        compact_token_ref: test_ref("compact-token"),
        proofset_ref: test_ref("proofset"),
        proof_refs: vec![test_ref("proof")],
        verification_key_refs: vec![test_ref("key")],
        caveat_decision_refs: vec![test_ref("caveat")],
        revocation_fact_refs: vec![test_ref("revocation")],
        replay_fact_refs: vec![test_ref("replay")],
        derived_grant_refs: vec![test_ref("derived-grant")],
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

fn proofset(token: GrantToken) -> GrantProofset {
    GrantProofset {
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        tokens: vec![token],
        policy_refs: vec![test_ref("policy")],
        resource_refs: vec![test_ref("resource-policy")],
        revocation_refs: Vec::new(),
        evidence_refs: vec![test_ref("evidence")],
    }
}

struct TokenSpec<'a> {
    kind: &'a str,
    ability: &'a str,
    scope: &'a str,
}

struct RequestSpec<'a> {
    ability: &'a str,
    scope: &'a str,
}

fn token(spec: TokenSpec<'_>, expires_at_tick: u64) -> GrantToken {
    GrantToken {
        token_kind: spec.kind.to_string(),
        issuer_ref: test_ref("issuer"),
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        resource_ref: test_ref("resource"),
        ability: spec.ability.to_string(),
        scope: spec.scope.to_string(),
        attenuation: "attenuated".to_string(),
        caveats: Vec::new(),
        expires_at_tick,
        revoked_refs: Vec::new(),
        policy_refs: vec![test_ref("policy")],
        resource_refs: vec![test_ref("resource-policy")],
        delegation_refs: vec![test_ref("delegation")],
        evidence_refs: vec![test_ref("token-evidence")],
    }
}

fn request(spec: RequestSpec<'_>, at_tick: u64) -> GrantRequest {
    GrantRequest {
        holder_ref: test_ref("holder"),
        session_ref: test_ref("session"),
        context_ref: test_ref("context"),
        resource_ref: test_ref("resource"),
        ability: spec.ability.to_string(),
        scope: spec.scope.to_string(),
        at_tick,
        required_policy_refs: vec![test_ref("policy")],
        required_resource_refs: vec![test_ref("resource-policy")],
        required_token_kind: Some("write-token".to_string()),
        caveat_context: Vec::new(),
    }
}

fn test_ref(label: &str) -> String {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("capability-test-ref", vec![
        molten_preserves_shell::string(label),
    ]))
    .expect("test ref")
}

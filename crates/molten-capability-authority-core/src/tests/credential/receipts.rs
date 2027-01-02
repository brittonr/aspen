//! UCAN verification receipts and claim admission records over `PackedValue`.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::credential::claim::*;
use crate::credential::tokens::*;
use crate::tests::support::*;

fn ucan_input() -> UcanVerificationInput {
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
        checks: UcanVerificationChecks::all_pass(),
    }
}

/// `value` with its last field, the checks record, replaced by `checks`.
fn with_checks(value: &PackedValue, checks: &[(&str, &str)]) -> PackedValue {
    let PackedValue::Record(record) = value else {
        panic!("expected a record")
    };
    let mut fields = record.fields.clone();
    *fields.last_mut().expect("checks field") = checks_value(checks);
    PackedValue::record((*record.label).clone(), fields)
}

fn selector() -> SubjectSelector {
    SubjectSelector {
        selector_kind: SELECTOR_EXACT_REF.to_string(),
        selector_value: test_ref("subject"),
        subject_kind: "artifact".to_string(),
        policy_refs: test_refs("selector-policy"),
        resource_refs: Vec::new(),
        caveats: Vec::new(),
    }
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn ucan_verification_records_round_trip_and_bind_their_decision() {
    let receipt = ucan_verification_receipt(&ucan_input()).expect("receipt");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.receipt_ref, canonical_hash(&receipt.value));
    let parsed = parse_ucan_verification_receipt_value(&receipt.value).expect("parse receipt");
    assert_eq!(parsed, receipt);
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn ucan_receipt_parser_denies_failing_checks_and_an_unbound_decision() {
    let receipt = ucan_verification_receipt(&ucan_input()).expect("receipt");
    let failing = with_checks(&receipt.value, &[("signature-valid", "fail"), ("decision-bound", "pass")]);
    let denial = parse_ucan_verification_receipt_value(&failing).expect_err("failing check");
    assert_eq!(denial.to_string(), "passing UCAN verification receipt has failing check signature-valid");
    let unbound = with_checks(&receipt.value, &[("decision-bound", "deny")]);
    let denial = parse_ucan_verification_receipt_value(&unbound).expect_err("unbound decision");
    assert_eq!(denial.to_string(), "UCAN verification receipt missing decision-bound check");
    let denial = parse_ucan_verification_receipt_value(&string("x")).expect_err("not a receipt");
    assert_eq!(denial.to_string(), "expected <ucan-verification-receipt-v1 ...> with arity 19");
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn imported_tokens_deny_and_reject_a_non_canonical_ref() {
    let token_ref = test_ref("token");
    let denial = imported_token_denial(ImportedTokenDenialInput {
        token_ref: &token_ref,
        operation: "node-control",
    })
    .expect("denial");
    assert_eq!(denial.decision, "deny");
    assert_eq!(denial.receipt_ref, canonical_hash(&denial.value));
    assert!(
        imported_token_denial(ImportedTokenDenialInput {
            token_ref: "blake3:short",
            operation: "node-control",
        })
        .is_err()
    );
}

// r[verify molten.claim_authority.subject_selectors]
#[test]
fn selectors_deny_unknown_kinds_and_empty_values() {
    let value = subject_selector_value(&selector()).expect("selector");
    assert!(readback_summary(&value).is_some_and(|summary| summary.contains("evidence candidate")));
    let unknown = SubjectSelector {
        selector_kind: "everything".to_string(),
        ..selector()
    };
    let denial = subject_selector_value(&unknown).expect_err("unknown kind");
    assert_eq!(denial.to_string(), "unsupported claim selector kind everything");
    let empty = SubjectSelector {
        selector_kind: SELECTOR_NAMESPACE.to_string(),
        selector_value: " ".to_string(),
        ..selector()
    };
    let denial = subject_selector_value(&empty).expect_err("empty value");
    assert_eq!(denial.to_string(), "claim selector value must not be empty");
    assert_eq!(readback_summary(&string("claim-subject-selector-v1")), None);
}

// r[verify molten.claim_authority.downstream_consumption]
#[test]
fn admission_names_only_the_exact_scope_field() {
    let mut fields = vec![string(""); 17];
    fields[9] = record("scope", vec![string("class-membership")]);
    let admission = record("authority-claim-admission-v1", fields.clone());
    assert!(admission_names_kind(&admission, "class-membership"));
    assert!(!admission_names_kind(&admission, "class"));
    fields[8] = record("ability", vec![string("membership")]);
    let other_field = record("authority-claim-admission-v1", fields);
    assert!(!admission_names_kind(&other_field, "membership"));
    let short = record("authority-claim-admission-v1", vec![record("scope", vec![string("class-membership")])]);
    assert!(!admission_names_kind(&short, "class-membership"));
}

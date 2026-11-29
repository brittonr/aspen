// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! The destructive evidence record: encoding, missing-evidence diagnostics, and requester fallback.

use super::*;

fn full_evidence(fx: &Fixture) -> DestructiveEvidence {
    DestructiveEvidence {
        requester_ref: Some(fx.requester.clone()),
        policy_refs: vec![token("policy")],
        authority_refs: vec![token("authority")],
        evidence_refs: vec![token("evidence")],
        retained_refs: Vec::new(),
        remote_peer_refs: vec![token("peer")],
        remote_refs: fx.remote.clone(),
        reference_index_refs: vec![token("index")],
        remote_gc_refs: vec![token("remote-gc")],
        remote_clearance_refs: vec![token("clearance")],
        is_reference_index_complete: true,
    }
}

fn with_first_field(value: &PackedValue, field: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        panic!("expected a record");
    };
    let mut fields = record.fields.clone();
    fields[0] = field;
    PackedValue::record((*record.label).clone(), fields)
}

#[test]
fn evidence_round_trips_with_and_without_a_requester() {
    let fx = fixture();
    for evidence in [full_evidence(&fx), DestructiveEvidence::default()] {
        let value = destructive_evidence_value(&evidence).expect("evidence value");
        assert_eq!(parse_destructive_evidence(&value), Ok(evidence));
    }
}

#[test]
fn missing_evidence_is_named_in_plan_order() {
    let empty = DestructiveEvidence::default();
    assert_eq!(destructive_evidence_diagnostics(&empty, ACTION_DELETE).expect("delete diagnostics"), [
        "retention-requester-missing",
        "retention-policy-missing",
        "delete-authority-missing",
        "retention-evidence-missing",
        "incomplete-reference-proof",
    ]);
    assert_eq!(destructive_evidence_diagnostics(&empty, ACTION_RETAIN).expect("retain diagnostics"), [
        "retention-requester-missing",
        "retention-policy-missing",
        "incomplete-reference-proof",
    ]);
    let fx = fixture();
    let uncovered = DestructiveEvidence {
        retained_refs: vec![token("dependency")],
        reference_index_refs: Vec::new(),
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        ..full_evidence(&fx)
    };
    assert_eq!(destructive_evidence_diagnostics(&uncovered, ACTION_DELETE).expect("uncovered diagnostics"), [
        "reference-index-evidence-missing",
        "retained-dependencies-present",
        "remote-gc-evidence-missing",
        "remote-clearance-evidence-missing",
    ]);
    assert!(destructive_evidence_diagnostics(&full_evidence(&fx), ACTION_DELETE).expect("full").is_empty());
}

#[test]
fn diagnostics_deny_unknown_actions_and_malformed_refs() {
    let empty = DestructiveEvidence::default();
    let shred = destructive_evidence_diagnostics(&empty, "shred");
    assert_eq!(shred, Err(KernelError::invalid_harness("unsupported retention action shred")));
    let malformed = DestructiveEvidence {
        policy_refs: vec!["bad".to_string()],
        ..DestructiveEvidence::default()
    };
    let error = validate_destructive_evidence(&malformed).expect_err("malformed policy ref");
    assert_eq!(
        error.to_string(),
        "retention policy ref must be a canonical content ref: invalid harness artifact: content ref must start with blake3:, got bad"
    );
}

#[test]
fn parse_denies_wrong_records_and_non_string_requesters() {
    let value = destructive_evidence_value(&DestructiveEvidence::default()).expect("evidence value");
    let numbered = molten_preserves_core::build::record("requester", vec![molten_preserves_core::build::u64_value(5)]);
    let expected = KernelError::invalid_harness("expected string for retention evidence requester");
    assert_eq!(parse_destructive_evidence(&with_first_field(&value, numbered)), Err(expected));
    let bare = molten_preserves_core::build::string("requester");
    let expected = KernelError::invalid_harness("expected retention evidence requester");
    assert_eq!(parse_destructive_evidence(&with_first_field(&value, bare)), Err(expected));
    let other = molten_preserves_core::build::record("retention-evidence-summary-v2", Vec::new());
    let expected = KernelError::invalid_harness("expected <retention-evidence-summary-v1 ...>");
    assert_eq!(parse_destructive_evidence(&other), Err(expected));
}

#[test]
fn requester_falls_back_to_the_synthetic_ref() {
    let fx = fixture();
    let anonymous = DestructiveEvidence::default();
    let fallback = crate::guard::synthetic_ref("gc-apply-missing-requester");
    assert_eq!(destructive_requester_ref(&anonymous, "gc-apply-missing-requester"), Ok(fallback));
    assert_eq!(destructive_requester_ref(&full_evidence(&fx), "unused"), Ok(fx.requester.clone()));
    assert!(destructive_has_authority(&full_evidence(&fx)));
    assert!(!destructive_has_authority(&anonymous));
    let unauthorized = DestructiveEvidence {
        authority_refs: Vec::new(),
        ..full_evidence(&fx)
    };
    assert!(!destructive_has_authority(&unauthorized));
}

#[hegel::test(test_cases = 32)]
fn hegel_drawn_evidence_round_trips_with_identical_diagnostics(tc: hegel::TestCase) {
    let draw = || tc.draw(hegel::generators::booleans());
    let refs = |is_present: bool, label: &str| if is_present { vec![token(label)] } else { Vec::new() };
    let evidence = DestructiveEvidence {
        requester_ref: draw().then(|| token("requester")),
        policy_refs: refs(draw(), "policy"),
        authority_refs: refs(draw(), "authority"),
        evidence_refs: refs(draw(), "evidence"),
        retained_refs: refs(draw(), "retained"),
        remote_peer_refs: refs(draw(), "peer"),
        remote_refs: refs(draw(), "remote"),
        reference_index_refs: refs(draw(), "index"),
        remote_gc_refs: refs(draw(), "remote-gc"),
        remote_clearance_refs: refs(draw(), "clearance"),
        is_reference_index_complete: draw(),
    };
    let value = destructive_evidence_value(&evidence).expect("evidence value");
    let parsed = parse_destructive_evidence(&value).expect("parse evidence");
    assert_eq!(parsed, evidence);
    let diagnostics = destructive_evidence_diagnostics(&parsed, ACTION_DELETE).expect("diagnostics");
    let is_requester_missing = diagnostics.iter().any(|note| note == "retention-requester-missing");
    assert_eq!(is_requester_missing, evidence.requester_ref.is_none());
}

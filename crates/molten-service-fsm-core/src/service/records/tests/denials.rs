//! Field-level accept and deny decisions of the readers and builders, with the shell's messages.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::super::*;
use super::fixtures::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `value` (a record fixture) with field `index` replaced.
fn with_field(value: &PackedValue, index: usize, field: PackedValue) -> PackedValue {
    let mut replaced = value.clone();
    if let PackedValue::Record(record) = &mut replaced {
        record.fields[index] = field;
    }
    replaced
}

fn status_denial(index: usize, field: PackedValue) -> String {
    parse_service_status(&with_field(&base().status, index, field))
        .expect_err("status denied")
        .to_string()
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn status_reader_denies_misshapen_fields() {
    let above = PackedValue::from(u128::from(u64::MAX) + 1);
    assert_eq!(
        status_denial(8, record("restart-count", vec![above])),
        "u64 out of range for restart-count: The value 18446744073709551616 is out of range"
    );
    assert_eq!(status_denial(8, record("restart-count", vec![string("1")])), "expected u64 for restart-count");
    assert_eq!(status_denial(2, record("state", vec![string("exploded")])), "unsupported service state exploded");
    assert_eq!(status_denial(4, record("demands", vec![string("x")])), "expected sequence for demands");
    assert_eq!(status_denial(4, record("demand", vec![sequence(Vec::new())])), "expected <demands ...>");
    let too_many = vec![test_ref("demand"); MAX_SERVICE_REFS + 1];
    assert_eq!(
        status_denial(4, record("demands", vec![refs_sequence(&too_many)])),
        "demands count 4097 exceeds bound 4096"
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn status_reader_requires_its_passing_check() {
    let failing = checks_value(&[("replay-identity-bound", "fail")]);
    assert_eq!(status_denial(11, failing), "service status missing passing replay-identity-bound check");
    let malformed = record("checks", vec![sequence(vec![record("check", vec![string("replay-identity-bound")])])]);
    assert_eq!(status_denial(11, malformed), "expected service check");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn optional_refs_accept_none_some_and_the_bare_string() {
    let reference = test_ref("manifest");
    for (field, expected) in [
        (record("none", Vec::new()), None),
        (record("some", vec![string(&reference)]), Some(reference.clone())),
        (string(&reference), Some(reference.clone())),
    ] {
        let status = with_field(&base().status, 3, record("manifest", vec![field]));
        assert_eq!(parse_service_status(&status).expect("optional manifest").manifest_ref, expected);
    }
    let short = status_denial(3, record("manifest", vec![record("some", vec![string("blake3:short")])]));
    assert!(short.starts_with("expected canonical content ref for optional service ref, got blake3:short: "));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn builders_deny_unsupported_vocabulary_and_empty_fields() {
    let mut policy = ServiceRestartPolicyInput {
        policy_id: "restart:web".to_string(),
        max_attempts: 2,
        window_steps: 0,
        backoff_steps: 1,
        resource_refs: vec![test_ref("resource")],
    };
    let error = service_restart_policy_value(&policy).expect_err("zero window");
    assert_eq!(error.to_string(), "service restart policy window must be positive");
    policy.window_steps = 1;
    assert!(service_restart_policy_value(&policy).is_ok());
    let link = ServiceLinkInput {
        supervisor_id: "supervisor:web".to_string(),
        parent_service_id: "web".to_string(),
        child_service_id: "svc:web".to_string(),
        propagation: "explode".to_string(),
        policy_refs: Vec::new(),
    };
    let error = service_link_value(&link).expect_err("bare service id");
    assert_eq!(error.to_string(), "expected svc: service id for service link parent service id, got web");
    let error = service_link_value(&ServiceLinkInput {
        parent_service_id: "svc:web".to_string(),
        ..link
    })
    .expect_err("unsupported propagation");
    assert_eq!(error.to_string(), "unsupported service failure propagation explode");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn receipts_deny_unsupported_operations_decisions_and_blank_diagnostics() {
    let receipt = ServiceLifecycleReceiptInput {
        operation: "explode".to_string(),
        decision: "pass".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: None,
        status_ref: None,
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
        effect_profile_refs: Vec::new(),
        supervision_refs: Vec::new(),
        diagnostics: vec![" ".to_string()],
    };
    let error = service_lifecycle_receipt_value(&receipt).expect_err("operation");
    assert_eq!(error.to_string(), "unsupported service lifecycle operation explode");
    let receipt = ServiceLifecycleReceiptInput {
        operation: "stop".to_string(),
        decision: "maybe".to_string(),
        ..receipt
    };
    let error = service_lifecycle_receipt_value(&receipt).expect_err("decision");
    assert_eq!(error.to_string(), "unsupported service decision maybe");
    let receipt = ServiceLifecycleReceiptInput {
        decision: "backoff".to_string(),
        ..receipt
    };
    let error = service_lifecycle_receipt_value(&receipt).expect_err("blank diagnostic");
    assert_eq!(error.to_string(), "service diagnostic must not be empty");
    let receipt = ServiceLifecycleReceiptInput {
        diagnostics: vec!["dependency waiting".to_string()],
        ..receipt
    };
    assert!(service_lifecycle_receipt_value(&receipt).is_ok());
}

//! The facade keeps every lifecycle ref and denial the shell produced before the extraction.
//!
//! The fixtures and goldens are the kernel's own parity modules, run here through the `IOValue`
//! facade wrappers.

#[path = "../../../../molten-service-fsm-core/src/phases/tests/parity/goldens.rs"]
mod goldens;
#[path = "../../../../molten-service-fsm-core/src/phases/tests/parity/records.rs"]
mod records;
#[path = "../../../../molten-service-fsm-core/src/phases/tests/parity/transitions.rs"]
mod transitions;

use goldens::*;

use super::*;
pub(crate) type PendingTurn = molten_engine_shell::PendingTurn;
pub(crate) type RuntimeScopeCleanup = molten_engine_shell::RuntimeScopeCleanup;
pub(crate) type RuntimeSnapshot = molten_engine_shell::RuntimeSnapshot;
pub(crate) type RuntimeState = molten_engine_shell::RuntimeState;
pub(crate) type RuntimeStep = molten_engine_shell::RuntimeStep;
pub(crate) type RuntimeTurnCause = molten_engine_shell::RuntimeTurnCause;
pub(crate) type RuntimeValue = molten_engine_shell::RuntimeValue;

type IoValue = preserves::IOValue;

pub(crate) fn cref(bytes: &[u8]) -> String {
    content_ref_from_bytes(bytes)
}

/// The rail ref of a kernel value after the `IOValue` bridge, so the shell identity is checked.
fn rail_ref(value: &molten_preserves_core::model::PackedValue) -> String {
    let value = molten_preserves_shell::iovalue_from_packed(value).expect("record iovalue");
    molten_preserves_shell::canonical_hash(&value).expect("rail ref")
}

pub(crate) fn probe_ref(probe: &LifecycleProbe) -> String {
    rail_ref(&probe_to_value(probe))
}

pub(crate) fn backoff_ref(profile: &BackoffProfile) -> String {
    rail_ref(&backoff_profile_to_value(profile))
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_lifecycle_record_keeps_the_expected_ref_through_the_facade() {
    let mut refs = Vec::with_capacity(LIFECYCLE_REFS.len());
    transitions::transition_refs(&mut refs);
    transitions::turn_failure_refs(&mut refs);
    records::cleanup_refs(&mut refs);
    records::monitor_refs(&mut refs);
    records::supervisor_refs(&mut refs);
    records::assertion_refs(&mut refs);
    records::probe_refs(&mut refs);
    assert_eq!(refs.len(), LIFECYCLE_REFS.len());
    for (fixture, reference) in &refs {
        assert_eq!(reference, golden_ref(fixture), "ref drift for {fixture}");
    }
    for (name, input) in transitions::transition_inputs() {
        let value = transition_value(&input).expect("transition value");
        let rail_ref = molten_preserves_shell::canonical_hash(&value).expect("rail ref");
        assert_eq!(rail_ref, golden_ref(&format!("transition.{name}")), "IOValue ref drift for {name}");
    }
}

struct RecordSlot {
    arity: usize,
    index: usize,
}

fn with_field(value: &IoValue, label: &'static str, slot: RecordSlot, field: IoValue) -> IoValue {
    let fields = value.collect_simple_record(label, Some(slot.arity)).expect("record");
    let mut items: Vec<IoValue> = fields.fields_iter().map(molten_preserves_shell::value_to_iovalue).collect();
    items[slot.index] = field;
    molten_preserves_shell::record(label, items)
}

fn assert_denial(case: &str, transition: &IoValue, receipt: &IoValue, expected_ref: Option<&str>) {
    let error = validate_transition_receipt(transition, receipt, expected_ref).expect_err(case);
    assert_eq!(error.to_string(), golden_denial(case), "denial drift for {case}");
}

fn transition_cases() -> Vec<(&'static str, usize, IoValue)> {
    use molten_preserves_shell::*;
    let state = record("state", vec![
        record("from", vec![string("declared")]),
        record("to", vec![string("flying")]),
    ]);
    // `cref(b"a")` (`blake3:1776…`) sorts after `cref(b"z")` (`blake3:1104…`): a descending pair.
    let unsorted = sequence(vec![string(cref(b"a")), string(cref(b"z"))]);
    let integer = |text| parse_text(text).expect("integer");
    let cases = vec![
        ("transition.schema", 0, string("wrong-schema")),
        ("transition.entity-arity", 1, record("entity", vec![string("actor")])),
        ("transition.entity-kind", 1, record("entity", vec![string("robot"), string("x")])),
        ("transition.entity-id-symbol", 1, record("entity", vec![string("actor"), symbol("x")])),
        ("transition.state", 2, state),
        ("transition.action-symbol", 3, record("action", vec![symbol("spawn")])),
        ("transition.action-unknown", 3, record("action", vec![string("jump")])),
        ("transition.cause-blank", 4, record("cause", vec![string(" ")])),
        ("transition.policy-not-sequence", 5, record("policy", vec![string("x")])),
        ("transition.policy-set", 5, record("policy", vec![parse_text("#{}").expect("set")])),
        ("transition.policy-item", 5, record("policy", vec![sequence(vec![symbol("x")])])),
        ("transition.policy-unsorted", 5, record("policy", vec![unsorted])),
        ("transition.supervisor-bare", 8, record("supervisor", vec![string(cref(b"s"))])),
        (
            "transition.supervisor-bad-ref",
            8,
            record("supervisor", vec![record("some", vec![string("blake3:short")])]),
        ),
        ("transition.step-string", 9, record("logical-step", vec![string("1")])),
        ("transition.step-negative", 9, record("logical-step", vec![integer("-1")])),
        ("transition.step-huge", 9, record("logical-step", vec![integer("18446744073709551616")])),
        ("transition.checks", 10, record("checks", Vec::new())),
    ];
    assert_eq!(cases.len(), 18);
    assert!(cases.iter().all(|(name, _, _)| name.starts_with("transition.")));
    cases
}

fn spawn_values() -> (IoValue, IoValue) {
    let (_, input) = transitions::transition_inputs().remove(0);
    let transition = transition_value(&input).expect("transition");
    let receipt = transition_receipt(&input).expect("receipt");
    (transition, molten_preserves_shell::iovalue_from_packed(&receipt.value).expect("receipt iovalue"))
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_iovalue_transitions_deny_with_the_expected_messages() {
    let (transition, receipt) = spawn_values();
    assert_denial("transition.label", &molten_preserves_shell::record("other", Vec::new()), &receipt, None);
    for (case, index, field) in transition_cases() {
        assert_denial(
            case,
            &with_field(&transition, "lifecycle-transition-v1", RecordSlot { arity: 11, index }, field),
            &receipt,
            None,
        );
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_iovalue_receipts_deny_with_the_expected_messages() {
    use molten_preserves_shell::*;
    let (transition, receipt) = spawn_values();
    let label = "lifecycle-transition-receipt-v1";
    let many = (0..33).map(|index| string(format!("d{index}"))).collect();
    let cases = [
        ("receipt.schema", 0, string("wrong")),
        ("receipt.transition-ref", 1, record("transition", vec![string("not-a-ref")])),
        ("receipt.decision", 2, record("decision", vec![string("maybe")])),
        ("receipt.diagnostics-bound", 3, record("diagnostics", vec![sequence(many)])),
        ("receipt.checks", 4, record("checks", Vec::new())),
    ];
    assert_denial("receipt.label", &transition, &record(label, Vec::new()), None);
    for (case, index, field) in cases {
        assert_denial(case, &transition, &with_field(&receipt, label, RecordSlot { arity: 5, index }, field), None);
    }
    assert_denial("receipt.hash", &transition, &receipt, Some(&cref(b"other")));
    let other = transition_value(&transitions::transition_inputs().remove(1).1).expect("other transition");
    assert_denial("receipt.transition-mismatch", &other, &receipt, None);
    let validation = validate_transition_receipt(&transition, &receipt, Some(golden_ref("receipt.spawn.pass")));
    assert_eq!(validation.expect("spawn receipt validates").decision, "pass");
}

use super::*;

// r[verify molten.fabric_execution.simulation]
// r[verify molten.fabric_execution.validation]
#[test]
fn replays_equal_receipts_and_preserves_unknown_without_retry() {
    let (profile, request) =
        canonical_request(ExecutionProfileKind::DeterministicSimulation, script_arguments("ignored-by-simulation"));
    let mut scripts = std::collections::BTreeMap::new();
    scripts.insert(HASH_B.to_string(), ScriptedObservation {
        process: scripted_process(ExecutionLifecycleState::Exited, EXPECTED_STDOUT),
    });
    let mut first = SimulatedAdapter::new(profile.clone(), MemoryPublisher::default(), scripts.clone())
        .expect("first simulation adapter");
    let mut second =
        SimulatedAdapter::new(profile.clone(), MemoryPublisher::default(), scripts).expect("second simulation adapter");
    let first_receipt = first.execute(&request, &resolved(Some(INPUT_BYTES.to_vec())), None).expect("first simulation");
    let second_receipt =
        second.execute(&request, &resolved(Some(INPUT_BYTES.to_vec())), None).expect("second simulation");
    assert_eq!(first_receipt.receipt_ref, second_receipt.receipt_ref);
    assert_eq!(first_receipt.value, second_receipt.value);

    let mut unknown_scripts = std::collections::BTreeMap::new();
    unknown_scripts.insert(HASH_B.to_string(), ScriptedObservation {
        process: scripted_process(ExecutionLifecycleState::Unknown, &[]),
    });
    let mut unknown = SimulatedAdapter::new(profile, MemoryPublisher::default(), unknown_scripts)
        .expect("unknown simulation adapter");
    let failure = unknown
        .execute(&request, &resolved(Some(INPUT_BYTES.to_vec())), None)
        .expect_err("unknown observation must not become success");
    assert_eq!(failure.kind, PortFailureKind::UnknownAfterStart);
    assert_eq!(unknown.reconcile(HASH_B, GENERATION), ReconciliationStatus::UnknownRequiresReconciliation);
}

// r[verify molten.fabric_execution.port_contract]
#[test]
fn unavailable_profile_has_no_hidden_fallback() {
    let failure = unavailable_port_failure(HASH_B);
    assert_eq!(failure.kind, PortFailureKind::ProfileUnavailable);
    assert!(failure.detail.contains("no fallback"));
    let live_profile = admit_profile(&descriptor(ExecutionProfileKind::LiveBoundedProcess)).expect("live profile");
    assert_eq!(
        SimulatedAdapter::new(live_profile, MemoryPublisher::default(), std::collections::BTreeMap::new()).err(),
        Some(SimulatedAdapterBuildError::WrongProfileKind)
    );
}

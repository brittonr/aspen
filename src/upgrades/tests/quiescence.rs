//! Session drains against protocol session gate receipts in the ledger, and the no-mutation
//! boundary of denied drains and cutovers.

use super::*;

type Path = std::path::Path;
type LifecycleGate = crate::conversation::LifecycleGate;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

const UPGRADE_TEST_COMPATIBILITY_EXPIRY: u64 = 32;

fn protocol_drain_gate(extra_diagnostics: Vec<String>) -> LifecycleGate {
    let lifecycle = crate::conversation::request_response_lifecycle().expect("protocol lifecycle");
    let operations = &lifecycle.operations;
    let gate = crate::conversation::gate_protocol_session_lifecycle_with_diagnostics(
        crate::conversation::LifecycleGateInput {
            install_receipt: lifecycle.install.value.clone(),
            initial_states: lifecycle.initial_states.iter().map(|state| state.value.clone()).collect(),
            operation_receipts: operations.iter().map(|operation| operation.receipt.value.clone()).collect(),
            messages: operations
                .iter()
                .filter_map(|operation| operation.message.as_ref().map(|m| m.value.clone()))
                .collect(),
            next_states: operations
                .iter()
                .filter_map(|operation| operation.next_state.as_ref().map(|s| s.value.clone()))
                .collect(),
        },
        extra_diagnostics,
    )
    .expect("protocol gate");
    debug_assert!(!gate.protocol_ref.is_empty());
    debug_assert!(!gate.receipt_ref.is_empty());
    gate
}

fn refs_sequence(values: &[String]) -> IoValue {
    sequence(values.iter().map(string).collect())
}

/// The gate's receipt with its final state refs replaced.
fn protocol_drain_gate_with_terminal_state_refs(gate: &LifecycleGate, terminal_state_refs: Vec<String>) -> IoValue {
    let receipt = crate::conversation::parse_protocol_session_gate_receipt(&gate.value).expect("parse gate receipt");
    let gate_status = if receipt.decision == "pass" { "pass" } else { "fail" };
    let check = |name: &str, status: &str| record("check", vec![string(name), string(status)]);
    let value = record("protocol-session-gate-receipt-v1", vec![
        string(crate::codec::PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA),
        record("decision", vec![string(&receipt.decision)]),
        record("install", vec![string(&receipt.install_ref)]),
        record("protocol", vec![string(&receipt.protocol_ref)]),
        record("sessions", vec![refs_sequence(&receipt.session_ids)]),
        record("initial-states", vec![refs_sequence(&receipt.initial_state_refs)]),
        record("operations", vec![refs_sequence(&receipt.operation_refs)]),
        record("messages", vec![refs_sequence(&receipt.message_refs)]),
        record("final-states", vec![refs_sequence(&terminal_state_refs)]),
        record("diagnostics", vec![refs_sequence(&receipt.diagnostics)]),
        record("checks", vec![sequence(vec![
            check("install-replay", gate_status),
            check("projected-operation-replay", gate_status),
            check("terminal-session-state", gate_status),
            check("transport-neutral-message", gate_status),
            check("protocol-session-gate-is-not-authority", "pass"),
        ])]),
    ]);
    debug_assert!(!receipt.install_ref.is_empty());
    debug_assert!(value.is_record());
    value
}

struct ProtocolTaskSpec<'a> {
    task_id: &'a str,
    kind: &'a str,
    from_ref: Option<&'a str>,
    to_ref: Option<&'a str>,
}

struct ProtocolDrainPlanSpec<'a> {
    gate_ref: &'a str,
    old_protocol_ref: &'a str,
    new_protocol_ref: &'a str,
}

fn protocol_task(spec: ProtocolTaskSpec<'_>, precondition_refs: Vec<String>) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: spec.task_id.to_string(),
        kind: spec.kind.to_string(),
        subject: "request-response-protocol".to_string(),
        from_ref: spec.from_ref.map(str::to_string),
        to_ref: spec.to_ref.map(str::to_string),
        precondition_refs,
        postcondition_refs: Vec::new(),
        reversible: spec.kind != "drain-sessions",
    }
}

fn protocol_drain_plan_input(spec: ProtocolDrainPlanSpec<'_>) -> UpgradePlanInput {
    UpgradePlanInput {
        session_id: "session-protocol-drain".to_string(),
        reason: "protocol drain".to_string(),
        summary: "drain protocol sessions before cutover".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![spec.old_protocol_ref.to_string(), spec.new_protocol_ref.to_string()],
        impact_refs: vec![spec.old_protocol_ref.to_string()],
        tasks: vec![protocol_task(
            ProtocolTaskSpec {
                task_id: "drain-sessions",
                kind: "drain-sessions",
                from_ref: Some(spec.old_protocol_ref),
                to_ref: Some(spec.new_protocol_ref),
            },
            vec![spec.gate_ref.to_string()],
        )],
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![spec.old_protocol_ref.to_string()],
            new_refs: vec![spec.new_protocol_ref.to_string()],
            expires_at: Some(UPGRADE_TEST_COMPATIBILITY_EXPIRY),
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: vec![spec.old_protocol_ref.to_string()],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![spec.gate_ref.to_string()],
        source_gate_receipt_values: source_gate_values(),
    }
}

/// Runs the drain of a fresh session over the plan built from `input` in its own store.
fn run_drain(root: &Path, store_name: &str, input: &UpgradePlanInput) -> crate::migrations::UpgradeReceipt {
    let store = UpgradeStore::open(&root.join(store_name)).expect("upgrade store");
    let created = create_session(&store, &upgrade_plan_value(input).expect("drain plan")).expect("create session");
    let executed = execute_task(&store, &root.join("ledger"), PlanTaskKey {
        plan_ref: &created.plan.plan_ref,
        task_id: "drain-sessions",
    })
    .expect("drain");
    executed.receipt
}

fn import_gate(root: &Path, gate: &IoValue) -> String {
    crate::journal::import_artifact(&root.join("ledger"), gate).expect("import gate").artifact_ref
}

#[test]
fn protocol_drain_task_requires_passing_protocol_gate_evidence() {
    let root = temp_dir("upgrade-protocol-drain");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let gate = protocol_drain_gate(Vec::new());
    let gate_ref = import_gate(&root, &crate::codec::iovalue_from_packed(&gate.value).expect("gate iovalue"));
    assert_eq!(gate_ref, gate.receipt_ref);
    let new_protocol_ref = test_ref("protocol-v2");
    let input = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &gate_ref,
        old_protocol_ref: &gate.protocol_ref,
        new_protocol_ref: &new_protocol_ref,
    });
    let created = create_session(&store, &upgrade_plan_value(&input).expect("plan")).expect("create session");
    let executed = execute_task(&store, &root.join("ledger"), PlanTaskKey {
        plan_ref: &created.plan.plan_ref,
        task_id: "drain-sessions",
    })
    .expect("execute drain task");
    assert_eq!(executed.receipt.decision, "pass");
    assert!(text(&executed.receipt.value).contains("protocol-session-drain"));
    assert!(status(&store, &created.plan.plan_ref).expect("status").remaining_task_ids.is_empty());
}

#[test]
fn protocol_drain_task_denies_missing_stale_or_mismatched_gate_evidence() {
    let root = temp_dir("upgrade-protocol-drain-deny");
    let gate = protocol_drain_gate(Vec::new());
    let new_protocol_ref = test_ref("protocol-v2");
    let denied_for = |store_name: &str, input: &UpgradePlanInput, expected: &str| {
        let receipt = run_drain(&root, store_name, input);
        assert_eq!(receipt.decision, "deny", "{store_name}");
        assert!(text(&receipt.value).contains(expected), "{store_name}: {expected}");
    };
    let missing_ref = test_ref("missing-protocol-gate");
    let missing = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &missing_ref,
        old_protocol_ref: &gate.protocol_ref,
        new_protocol_ref: &new_protocol_ref,
    });
    denied_for("missing-upgrades", &missing, "not readable from ledger");

    let denied_gate = protocol_drain_gate(vec!["stale protocol lifecycle evidence".to_string()]);
    let denied_ref = import_gate(&root, &crate::codec::iovalue_from_packed(&denied_gate.value).expect("iovalue"));
    denied_for(
        "denied-upgrades",
        &protocol_drain_plan_input(ProtocolDrainPlanSpec {
            gate_ref: &denied_ref,
            old_protocol_ref: &gate.protocol_ref,
            new_protocol_ref: &new_protocol_ref,
        }),
        "denied with decision",
    );

    let gate_ref = import_gate(&root, &crate::codec::iovalue_from_packed(&gate.value).expect("gate iovalue"));
    let wrong_protocol = test_ref("wrong-protocol");
    let mismatch = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &gate_ref,
        old_protocol_ref: &wrong_protocol,
        new_protocol_ref: &new_protocol_ref,
    });
    denied_for("mismatch-upgrades", &mismatch, "expected one of");

    let mut stale = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &gate_ref,
        old_protocol_ref: &gate.protocol_ref,
        new_protocol_ref: &new_protocol_ref,
    });
    stale.compatibility.old_refs = vec![test_ref("stale-protocol-v1")];
    denied_for("stale-compat-upgrades", &stale, "stale compatibility ref");

    let empty_terminal_ref = import_gate(&root, &protocol_drain_gate_with_terminal_state_refs(&gate, Vec::new()));
    let empty_terminal = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &empty_terminal_ref,
        old_protocol_ref: &gate.protocol_ref,
        new_protocol_ref: &new_protocol_ref,
    });
    denied_for("empty-terminal-upgrades", &empty_terminal, "does not bind terminal session state");
}

#[test]
fn denied_protocol_drain_and_cutover_preserve_pre_cutover_state() {
    let root = temp_dir("upgrade-protocol-no-mutation");
    let ledger_root = root.join("ledger");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let gate = protocol_drain_gate(Vec::new());
    let (old_ref, new_ref) = (gate.protocol_ref.as_str(), test_ref("protocol-v2"));
    let missing_gate_ref = test_ref("missing-protocol-gate");
    let mut input = protocol_drain_plan_input(ProtocolDrainPlanSpec {
        gate_ref: &missing_gate_ref,
        old_protocol_ref: old_ref,
        new_protocol_ref: &new_ref,
    });
    input.tasks = vec![
        protocol_task(
            ProtocolTaskSpec {
                task_id: "transcript-gate",
                kind: "transcript-rerun",
                from_ref: None,
                to_ref: None,
            },
            vec![missing_gate_ref.clone()],
        ),
        protocol_task(
            ProtocolTaskSpec {
                task_id: "drain-sessions",
                kind: "drain-sessions",
                from_ref: Some(old_ref),
                to_ref: Some(new_ref.as_str()),
            },
            vec![missing_gate_ref.clone()],
        ),
        protocol_task(
            ProtocolTaskSpec {
                task_id: "cutover",
                kind: "cutover",
                from_ref: Some(old_ref),
                to_ref: Some(new_ref.as_str()),
            },
            Vec::new(),
        ),
    ];
    let created = create_session(&store, &upgrade_plan_value(&input).expect("cutover drain plan")).expect("session");
    set_name_pointer(&store, NamePointerTarget {
        name: "request-response-protocol",
        artifact_ref: old_ref,
    })
    .expect("initial routing pointer");
    let plan_ref = &created.plan.plan_ref;
    let transcript = execute_task(&store, &ledger_root, PlanTaskKey {
        plan_ref,
        task_id: "transcript-gate",
    })
    .expect("transcript pass");
    assert_eq!(transcript.receipt.decision, "pass");
    for task_id in ["drain-sessions", "cutover"] {
        let before = crate::migrations::shelf::upgrade_state_snapshot_ref(&store).expect("before snapshot");
        let denied =
            execute_task(&store, &ledger_root, PlanTaskKey { plan_ref, task_id }).expect("execute denied task");
        let after = crate::migrations::shelf::upgrade_state_snapshot_ref(&store).expect("after snapshot");
        assert_eq!((denied.receipt.decision.as_str(), before), ("deny", after), "{task_id}");
        assert!(text(&denied.receipt.value).contains("no-mutation-on-deny"), "{task_id}");
    }
    let pointer = read_name_pointer(&store, "request-response-protocol")
        .expect("read pointer")
        .expect("pointer exists");
    assert_eq!(pointer.artifact_ref, gate.protocol_ref);
}

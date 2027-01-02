use crate::tests::*;

#[test]
fn upgrade_protocol_drain_task_gates_on_ledger_protocol_evidence() {
    let dir = temp_dir("upgrade-cli-protocol-drain");
    let fixture = protocol_drain_fixture(&dir);
    protocol_drain_with_ledger_gate_passes(&fixture);
    protocol_drain_without_ledger_gate_denies(fixture);
}

struct ProtocolDrainFixture {
    dir: PathBuf,
    ledger_root: PathBuf,
    store: PathBuf,
    old_protocol_ref: String,
    new_protocol_ref: String,
    gate_ref: String,
}

fn protocol_drain_fixture(dir: &Path) -> ProtocolDrainFixture {
    let ledger_root = dir.join("ledger");
    let lifecycle = molten::conversation::request_response_lifecycle().expect("protocol lifecycle");
    let gate = protocol_gate_for_lifecycle(&lifecycle);
    let gate_value = molten::codec::iovalue_from_packed(&gate.value).expect("gate iovalue");
    let gate_ref = molten::journal::import_artifact(&ledger_root, &gate_value)
        .expect("import protocol gate")
        .artifact_ref;
    ProtocolDrainFixture {
        dir: dir.to_path_buf(),
        ledger_root,
        store: dir.join("upgrades"),
        old_protocol_ref: gate.protocol_ref,
        new_protocol_ref: test_ref("cli-protocol-v2"),
        gate_ref,
    }
}

fn protocol_gate_for_lifecycle(
    lifecycle: &molten::conversation::RequestResponseLifecycle,
) -> molten::conversation::LifecycleGate {
    molten::conversation::gate_protocol_session_lifecycle(molten::conversation::LifecycleGateInput {
        install_receipt: lifecycle.install.value.clone(),
        initial_states: lifecycle.initial_states.iter().map(|state| state.value.clone()).collect(),
        operation_receipts: lifecycle.operations.iter().map(|operation| operation.receipt.value.clone()).collect(),
        messages: lifecycle
            .operations
            .iter()
            .filter_map(|operation| operation.message.as_ref().map(|message| message.value.clone()))
            .collect(),
        next_states: lifecycle
            .operations
            .iter()
            .filter_map(|operation| operation.next_state.as_ref().map(|state| state.value.clone()))
            .collect(),
    })
    .expect("protocol gate")
}

fn protocol_drain_with_ledger_gate_passes(fixture: &ProtocolDrainFixture) {
    let plan_value = protocol_drain_plan_value(PlanSpec {
        session_id: "cli-protocol-drain",
        summary: "drain protocol sessions before name cutover",
        refs: ProtocolPair {
            old_protocol_ref: &fixture.old_protocol_ref,
            new_protocol_ref: &fixture.new_protocol_ref,
        },
        precondition_ref: fixture.gate_ref.clone(),
    });
    let plan = create_protocol_drain_session(
        fixture,
        plan_value,
        SessionFiles {
            plan_name: "protocol-drain-plan.preserves",
            receipt_name: "protocol-drain-create.preserves",
        },
        fixture.store.clone(),
    );
    let receipt_out = fixture.dir.join("protocol-drain-task.preserves");
    run_protocol_drain_task(
        TaskRoots {
            store: fixture.store.clone(),
            ledger: fixture.ledger_root.clone(),
        },
        plan.plan_ref,
        &receipt_out,
    );
    let receipt = parse_protocol_drain_receipt(&receipt_out);
    assert_eq!(receipt.decision, "pass");
    assert!(to_text(&receipt.value).expect("receipt text").contains("protocol-session-drain"));
}

fn protocol_drain_without_ledger_gate_denies(fixture: ProtocolDrainFixture) {
    let missing_store = fixture.dir.join("missing-upgrades");
    let plan_value = protocol_drain_plan_value(PlanSpec {
        session_id: "cli-protocol-drain-missing",
        summary: "missing protocol gate evidence denies",
        refs: ProtocolPair {
            old_protocol_ref: &fixture.old_protocol_ref,
            new_protocol_ref: &fixture.new_protocol_ref,
        },
        precondition_ref: test_ref("cli-missing-protocol-gate"),
    });
    let plan = create_protocol_drain_session(
        &fixture,
        plan_value,
        SessionFiles {
            plan_name: "protocol-drain-missing-plan.preserves",
            receipt_name: "protocol-drain-missing-create.preserves",
        },
        missing_store.clone(),
    );
    let receipt_out = fixture.dir.join("protocol-drain-missing-task.preserves");
    run_protocol_drain_task(
        TaskRoots {
            store: missing_store,
            ledger: fixture.dir.join("ledger"),
        },
        plan.plan_ref,
        &receipt_out,
    );
    let receipt = parse_protocol_drain_receipt(&receipt_out);
    assert_eq!(receipt.decision, "deny");
    assert!(to_text(&receipt.value).expect("missing receipt text").contains("not readable from ledger"));
}

#[derive(Clone, Copy)]
struct ProtocolPair<'a> {
    old_protocol_ref: &'a str,
    new_protocol_ref: &'a str,
}

struct PlanSpec<'a> {
    session_id: &'a str,
    summary: &'a str,
    refs: ProtocolPair<'a>,
    precondition_ref: String,
}

struct SessionFiles<'a> {
    plan_name: &'a str,
    receipt_name: &'a str,
}

struct TaskRoots {
    store: PathBuf,
    ledger: PathBuf,
}

fn protocol_drain_plan_value(spec: PlanSpec<'_>) -> preserves::IOValue {
    molten::migrations::upgrade_plan_value(&molten::migrations::UpgradePlanInput {
        session_id: spec.session_id.to_string(),
        reason: "protocol drain".to_string(),
        summary: spec.summary.to_string(),
        initiator_ref: test_ref("upgrade-initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![
            spec.refs.old_protocol_ref.to_string(),
            spec.refs.new_protocol_ref.to_string(),
        ],
        impact_refs: vec![spec.refs.old_protocol_ref.to_string()],
        tasks: vec![protocol_drain_task(spec.refs, spec.precondition_ref)],
        compatibility: protocol_drain_compatibility(spec.refs),
        rollback_refs: vec![test_ref("rollback")],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("upgrade-evidence")],
        source_gate_receipt_values: vec![
            molten::quality::synthetic_clean_lint_receipt_for_tests().expect("source gate fixture"),
        ],
    })
    .expect("protocol drain plan")
}

fn protocol_drain_task(refs: ProtocolPair<'_>, precondition_ref: String) -> molten::migrations::UpgradeTaskInput {
    molten::migrations::UpgradeTaskInput {
        task_id: "drain-sessions".to_string(),
        kind: "drain-sessions".to_string(),
        subject: "request-response-protocol".to_string(),
        from_ref: Some(refs.old_protocol_ref.to_string()),
        to_ref: Some(refs.new_protocol_ref.to_string()),
        precondition_refs: vec![precondition_ref],
        postcondition_refs: Vec::new(),
        reversible: false,
    }
}

fn protocol_drain_compatibility(refs: ProtocolPair<'_>) -> molten::migrations::UpgradeCompatibilityWindow {
    molten::migrations::UpgradeCompatibilityWindow {
        old_refs: vec![refs.old_protocol_ref.to_string()],
        new_refs: vec![refs.new_protocol_ref.to_string()],
        expires_at: Some(64),
        policy_refs: vec![test_ref("compat-policy")],
    }
}

fn create_protocol_drain_session(
    fixture: &ProtocolDrainFixture,
    plan_value: preserves::IOValue,
    files: SessionFiles<'_>,
    store: PathBuf,
) -> molten::migrations::UpgradePlan {
    let plan_file = fixture.dir.join(files.plan_name);
    write_file(&plan_file, &to_text(&plan_value).expect("plan text")).expect("write protocol drain plan");
    let plan = molten::migrations::parse_upgrade_plan(&plan_value).expect("parse plan");
    run_upgrade_command(UpgradeCommand::Create {
        plan: plan_file,
        store,
        receipt_out: Some(fixture.dir.join(files.receipt_name)),
    })
    .expect("create protocol drain session");
    plan
}

fn run_protocol_drain_task(roots: TaskRoots, plan_ref: String, receipt_out: &Path) {
    run_upgrade_command(UpgradeCommand::RunTask {
        store: roots.store,
        ledger: roots.ledger,
        plan_ref,
        task_id: "drain-sessions".to_string(),
        receipt_out: Some(receipt_out.to_path_buf()),
    })
    .expect("run protocol drain task");
}

fn parse_protocol_drain_receipt(receipt_out: &Path) -> molten::migrations::UpgradeReceipt {
    molten::migrations::parse_upgrade_receipt(&read_preserves_file(receipt_out).expect("read receipt"))
        .expect("parse receipt")
}

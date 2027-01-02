//! Session drains (with their captured receipt refs), protocol gate evidence parsing, the
//! no-mutation boundary, and task order.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use std::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::fixtures::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The protocol ref of the capture's request-response lifecycle fixture.
const PROTOCOL_REF: &str = "blake3:5478dc89c346382139b3ae18ac517d56c306c2acc89143ff00c931aea2496eaf";
/// The source-gate validation ref the capture recorded for drain plans over `PROTOCOL_REF`.
const DRAIN_VALIDATION_REF: &str = "blake3:6a4215f11408cd2b9391893205f14f1e10bb47e0e45482749bbc12f61974141a";
const PASS_GATE_REF: &str = "blake3:f52e1ee6f368303e60994d762bc99e89ec63e5dcef59b280cdf47ddfe11560b1";

struct DrainPlanSpec<'a> {
    gate_ref: &'a str,
    protocol_ref: &'a str,
    validation_ref: &'a str,
    plan_ref: &'a str,
}

struct GateSpec<'a> {
    gate_ref: &'a str,
    decision: &'a str,
}

fn drain_plan(spec: DrainPlanSpec<'_>) -> UpgradePlan {
    let new_protocol = test_ref("protocol-v2");
    let mut input = plan_input(
        vec![UpgradeTaskInput {
            task_id: "drain".to_string(),
            kind: "drain-sessions".to_string(),
            subject: "request-response-protocol".to_string(),
            from_ref: Some(spec.protocol_ref.to_string()),
            to_ref: Some(new_protocol.clone()),
            precondition_refs: vec![spec.gate_ref.to_string()],
            postcondition_refs: Vec::new(),
            reversible: false,
        }],
        vec![spec.protocol_ref.to_string()],
    );
    input.affected_refs = vec![spec.protocol_ref.to_string(), new_protocol.clone()];
    input.impact_refs = vec![spec.protocol_ref.to_string()];
    input.compatibility.old_refs = vec![spec.protocol_ref.to_string()];
    input.compatibility.new_refs = vec![new_protocol];
    assert_eq!(input.affected_refs.len(), 2);
    assert_eq!(input.tasks.len(), 1);
    pinned_plan(&input, PlanPin {
        validation_ref: spec.validation_ref,
        expected_ref: spec.plan_ref,
    })
}

fn gate(spec: GateSpec<'_>, terminal_state_refs: Vec<String>) -> ProtocolDrainGateEvidence {
    ProtocolDrainGateEvidence {
        gate_ref: spec.gate_ref.to_string(),
        decision: spec.decision.to_string(),
        protocol_ref: PROTOCOL_REF.to_string(),
        session_ids: vec!["session:1".to_string()],
        terminal_state_refs,
    }
}

fn drain_receipt_ref(plan: &UpgradePlan, gates: &[ProtocolDrainGateEvidence], snapshot_ref: &str) -> String {
    let task = &plan.tasks[0];
    let evidence_refs = crate::migrations::protocol_drain_evidence_refs(task).expect("evidence refs");
    let outcome =
        crate::migrations::drain_outcome(plan, task, &evidence_refs, gates, Vec::new()).expect("drain outcome");
    task_receipt_ref(
        plan,
        ReceiptTaskContext {
            task_id: "drain",
            snapshot_ref,
        },
        outcome,
    )
}

#[test]
fn drain_receipts_keep_their_canonical_refs() {
    let terminal = vec![test_ref("terminal-state")];
    let wrong_protocol = test_ref("wrong-protocol");
    let denied_gate_ref = "blake3:62ff79cfe1276fcafc508fde43c44ea234186e54ca04fd1258eb54be4b4683ec";
    let wrong_val = "blake3:a6b3f485b90231665f15074898a6449c9c6d0abd81a3c127ae54d454cc80fabe";
    let cases = [
        (
            PASS_GATE_REF,
            PROTOCOL_REF,
            DRAIN_VALIDATION_REF,
            "blake3:2e23d712b894b627bcbd6fc9ca9dd9c7b88234e5db46654b1741b9d153cc24fe",
            "pass",
            "",
            "blake3:21b37b02fe1123311ac23e74592eaaa39aa28135e69c7817f9ba2dbf4643ab15",
        ),
        (
            denied_gate_ref,
            PROTOCOL_REF,
            DRAIN_VALIDATION_REF,
            "blake3:d848f1468aa605acc80b7aaf1987921b7d3167813a5643be0be163c7a45b4978",
            "deny",
            "blake3:94b759bd98aaa7317c510001aaf5787bc5aad16207c75e591c30136e2cb142cb",
            "blake3:a389146143b54de7ddc63be4b452f15f22a9306ff1c47ea67a54702b3662980e",
        ),
        (
            PASS_GATE_REF,
            wrong_protocol.as_str(),
            wrong_val,
            "blake3:7f558071a078cdf4b613b99336343b1d86c61de67d9899ab213d28792844aa97",
            "pass",
            "blake3:6af7efb0b02c18dc2cb7f19c45de0c523da22a8b9b06cda4e964f6946c050c70",
            "blake3:3d170bb2112ab46247063bb59a67e9f48ab3a770290feccc17dd07c526855f08",
        ),
    ];
    for (gate_ref, protocol_ref, validation_ref, plan_ref, decision, snapshot, expected) in cases {
        let plan = drain_plan(DrainPlanSpec {
            gate_ref,
            protocol_ref,
            validation_ref,
            plan_ref,
        });
        let receipt = drain_receipt_ref(&plan, &[gate(GateSpec { gate_ref, decision }, terminal.clone())], snapshot);
        assert_eq!(receipt, expected);
    }
}

#[test]
fn drain_denies_unread_or_non_terminal_gates() {
    let plan_ref = "blake3:2e23d712b894b627bcbd6fc9ca9dd9c7b88234e5db46654b1741b9d153cc24fe";
    let plan = drain_plan(DrainPlanSpec {
        gate_ref: PASS_GATE_REF,
        protocol_ref: PROTOCOL_REF,
        validation_ref: DRAIN_VALIDATION_REF,
        plan_ref: plan_ref,
    });
    let task = &plan.tasks[0];
    let evidence_refs = [PASS_GATE_REF.to_string()];
    let unread = vec!["protocol drain evidence is not readable".to_string()];
    let outcome = crate::migrations::drain_outcome(&plan, task, &evidence_refs, &[], unread).expect("outcome");
    let expected_diagnostics = [
        "protocol drain evidence is not readable",
        "drain-sessions task did not bind any readable protocol session gate receipts",
    ];
    assert_eq!(
        (outcome.decision, outcome.diagnostics.as_slice()),
        ("deny", expected_diagnostics.map(String::from).as_slice())
    );
    let open_gate = [gate(
        GateSpec {
            gate_ref: PASS_GATE_REF,
            decision: "pass",
        },
        Vec::new(),
    )];
    let outcome =
        crate::migrations::drain_outcome(&plan, task, &evidence_refs, &open_gate, Vec::new()).expect("outcome");
    let diagnostic = format!("protocol drain gate {PASS_GATE_REF} does not bind terminal session state");
    assert_eq!((outcome.decision, outcome.diagnostics), ("deny", vec![diagnostic]));
}

#[test]
fn drain_without_evidence_or_protocol_binding_is_refused() {
    let plan_ref = "blake3:2e23d712b894b627bcbd6fc9ca9dd9c7b88234e5db46654b1741b9d153cc24fe";
    let plan = drain_plan(DrainPlanSpec {
        gate_ref: PASS_GATE_REF,
        protocol_ref: PROTOCOL_REF,
        validation_ref: DRAIN_VALIDATION_REF,
        plan_ref: plan_ref,
    });
    let mut task = plan.tasks[0].clone();
    task.precondition_refs.clear();
    let outcome = crate::migrations::drain_outcome(&plan, &task, &[], &[], Vec::new()).expect("outcome");
    let missing = "drain-sessions task requires a protocol-session-gate-receipt-v1 precondition or postcondition ref";
    assert_eq!((outcome.decision, outcome.diagnostics), ("deny", vec![missing.to_string()]));
    let mut unbound = plan.clone();
    unbound.affected_refs.clear();
    unbound.compatibility.old_refs.clear();
    task.from_ref = None;
    task.subject = "not-a-ref".to_string();
    let refused = crate::migrations::drain_outcome(&unbound, &task, &[], &[], Vec::new()).expect_err("no binding");
    assert_eq!(refused.to_string(), "drain-sessions task has no protocol ref binding");
}

fn gate_receipt_value(decision: &str, final_state_refs: &[String]) -> PackedValue {
    let status = if decision == "pass" { "pass" } else { "fail" };
    let check = |name: &str, status: &str| record("check", vec![string(name), string(status)]);
    assert!(!decision.is_empty());
    assert_eq!(status == "pass", decision == "pass");
    record("protocol-session-gate-receipt-v1", vec![
        string(PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("install", vec![string(test_ref("install"))]),
        record("protocol", vec![string(PROTOCOL_REF)]),
        record("sessions", vec![refs_sequence(&["session:1"])]),
        record("initial-states", vec![refs_sequence(&[test_ref("initial")])]),
        record("operations", vec![refs_sequence(&[test_ref("operation")])]),
        record("messages", vec![refs_sequence(&[test_ref("message")])]),
        record("final-states", vec![refs_sequence(final_state_refs)]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("checks", vec![sequence(vec![
            check("install-replay", status),
            check("projected-operation-replay", status),
            check("terminal-session-state", status),
            check("transport-neutral-message", status),
            check("protocol-session-gate-is-not-authority", "pass"),
        ])]),
    ])
}

#[test]
fn drain_gate_evidence_reads_protocol_session_gate_receipts_only() {
    let terminal = vec![test_ref("terminal-state")];
    let value = gate_receipt_value("pass", &terminal);
    let evidence = crate::migrations::drain_gate_evidence("blake3:gate", &value).expect("gate evidence");
    let expected = (molten_preserves_core::build::canonical_hash(&value), PROTOCOL_REF.to_string(), terminal);
    assert_eq!((evidence.gate_ref, evidence.protocol_ref, evidence.terminal_state_refs), expected);
    let not_a_gate =
        crate::migrations::drain_gate_evidence("blake3:gate", &record("other", Vec::new())).expect_err("denied");
    let prefix =
        "protocol drain evidence blake3:gate is not a protocol session gate receipt: invalid harness artifact: ";
    assert!(not_a_gate.starts_with(prefix), "{not_a_gate}");
}

#[test]
fn a_denial_that_moved_state_is_diagnosed() {
    let before = test_ref("before");
    let after = test_ref("after");
    let input = UpgradeMutationBoundaryInput {
        operation: "cutover",
        decision: "deny",
        before_state_ref: &before,
        after_state_ref: &after,
    };
    let moved = crate::migrations::evaluate_upgrade_no_mutation_boundary(&input).expect("boundary");
    let diagnostic = format!("upgrade cutover denial mutated pre-cutover state: before {before} after {after}");
    assert_eq!((moved.diagnostics, moved.checks), (vec![diagnostic], vec![("no-mutation-on-deny", "fail")]));
    let passed = crate::migrations::evaluate_upgrade_no_mutation_boundary(&UpgradeMutationBoundaryInput {
        decision: "pass",
        ..input
    })
    .expect("pass boundary");
    assert_eq!((passed.diagnostics, passed.checks), (Vec::<String>::new(), vec![("no-mutation-on-deny", "pass")]));
    let unknown = UpgradeMutationBoundaryInput {
        decision: "maybe",
        ..input
    };
    let refused = crate::migrations::evaluate_upgrade_no_mutation_boundary(&unknown).expect_err("unknown decision");
    assert_eq!(refused.to_string(), "unsupported upgrade no-mutation decision maybe");
}

#[test]
fn task_order_follows_receipt_backed_completion() {
    let tasks = [
        ("transcript", "transcript-rerun", (None, None), &["replay-pass"][..]),
        ("docs", "update-docs", (None, None), &[]),
        ("cutover", "cutover", super::fixtures::both(), &[]),
    ]
    .into_iter()
    .map(|(task_id, kind, refs, pre)| super::fixtures::task(TaskSpec { task_id, kind }, refs, pre, &[]))
    .collect();
    let plan_value = crate::migrations::upgrade_plan_value(
        &plan_input(tasks, vec![super::fixtures::old()]),
        &mut super::fixtures::FixedGate::passing(super::fixtures::PARITY_VALIDATION_REF),
    )
    .expect("plan");
    let plan = crate::migrations::parse_upgrade_plan(&plan_value).expect("parse");
    let mut transcript_done = Completed(["transcript"].into_iter().collect());
    let pending =
        crate::migrations::first_incomplete_prior_task(&plan, "cutover", &mut transcript_done).expect("order");
    assert_eq!(pending.as_deref(), Some("docs"));
    let refused = crate::migrations::prior_task_denial(&plan.tasks[1], "transcript");
    assert_eq!(refused.to_string(), "upgrade task docs cannot run before prior task transcript completes");
    let mut all_done = Completed(BTreeSet::from(["transcript", "docs"]));
    assert_eq!(
        crate::migrations::first_incomplete_prior_task(&plan, "cutover", &mut all_done).expect("order"),
        None
    );
}

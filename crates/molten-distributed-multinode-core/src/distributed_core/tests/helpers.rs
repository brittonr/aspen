use super::*;

/// One fixture per direct negative fault, each denied before any side effect.
pub(super) fn negative_fault_fixtures() -> [NegativeFaultFixture; 6] {
    [
        NegativeFaultFixture {
            fault_kind: FAULT_STALE_EVIDENCE,
            operation_id: "op-stale",
            fault_diagnostic: "stale-ledger-ref",
            expected_diagnostic: "stale-evidence-denied-before-side-effects",
            requires_quorum: false,
            drop_authority: false,
        },
        NegativeFaultFixture {
            fault_kind: FAULT_CORRUPTED_RECEIPT,
            operation_id: "op-corrupt",
            fault_diagnostic: "tampered-receipt",
            expected_diagnostic: "corrupted-receipt-denied-before-side-effects",
            requires_quorum: false,
            drop_authority: false,
        },
        NegativeFaultFixture {
            fault_kind: FAULT_RESOURCE_PRESSURE,
            operation_id: "op-pressure",
            fault_diagnostic: "budget-exhausted",
            expected_diagnostic: "resource-pressure-denied-before-side-effects",
            requires_quorum: false,
            drop_authority: false,
        },
        NegativeFaultFixture {
            fault_kind: FAULT_UNAUTHORIZED_TRANSPORT,
            operation_id: "op-transport",
            fault_diagnostic: "transport-only",
            expected_diagnostic: "transport-evidence-does-not-grant-authority",
            requires_quorum: false,
            drop_authority: true,
        },
        NegativeFaultFixture {
            fault_kind: FAULT_AMBIENT_STATE_DRIFT,
            operation_id: "op-ambient",
            fault_diagnostic: "host-path-drift",
            expected_diagnostic: "undeclared-ambient-state",
            requires_quorum: false,
            drop_authority: false,
        },
        NegativeFaultFixture {
            fault_kind: FAULT_PARTITION,
            operation_id: "op-quorum",
            fault_diagnostic: "partition-window",
            expected_diagnostic: "partitioned-quorum-denied-before-side-effects",
            requires_quorum: true,
            drop_authority: false,
        },
    ]
}

pub(super) struct VerificationEvidenceSpec<'a> {
    pub(super) requirement_id: &'a str,
    pub(super) kind: &'a str,
}

pub(super) fn verification_evidence(
    spec: VerificationEvidenceSpec<'_>,
) -> molten_evidence_cluster_shell::trace_core::VerificationArtifact {
    let requirement_id = spec.requirement_id;
    let kind = spec.kind;
    let artifact_ref = local_ref(&format!("traceability:{requirement_id}:{kind}"));
    molten_evidence_cluster_shell::trace_core::VerificationArtifact {
        target: format!("src/testing/distributed.rs::{requirement_id}:{kind}"),
        command: format!("cargo test --lib {requirement_id}_{kind}"),
        artifact_ref: artifact_ref.clone(),
        artifact_refs: vec![artifact_ref.clone()],
        target_exists: true,
        artifact_present: true,
        source: "verification-run-receipt".to_string(),
        receipt_ref: Some(artifact_ref),
        expected_decision: expected_trace_decision(kind).to_string(),
        receipt_diagnostics: Vec::new(),
    }
}

pub(super) fn expected_trace_decision(kind: &str) -> &'static str {
    if kind == "positive" {
        PASS_DECISION
    } else {
        DENY_DECISION
    }
}

pub(super) fn composite_replay_cases() -> Vec<CompositeFaultCase> {
    vec![
        composite_case(CompositeCaseSpec {
            case_id: "duplicate-after-restart",
            invariant_name: "duplicate commit suppression after restart",
            faults: vec![
                fault(FaultSpec {
                    kind: FAULT_RESTART,
                    operation_id: "op-restart",
                    diagnostic: "restart-window",
                }),
                fault(FaultSpec {
                    kind: FAULT_DUPLICATE,
                    operation_id: "op-duplicate",
                    diagnostic: "duplicate-delivery",
                }),
            ],
            commands: vec![command("op-restart"), command("op-duplicate")],
            expected_decision: PASS_DECISION,
        }),
        composite_case(CompositeCaseSpec {
            case_id: "reorder-with-reconcile",
            invariant_name: "reorder still reconciles ack evidence",
            faults: vec![fault(FaultSpec {
                kind: FAULT_REORDER,
                operation_id: "op-reorder",
                diagnostic: "ack-reordered",
            })],
            commands: vec![command("op-reorder")],
            expected_decision: PASS_DECISION,
        }),
        composite_case(CompositeCaseSpec {
            case_id: "crash-during-dispatch",
            invariant_name: "crash during dispatch replays deterministically",
            faults: vec![fault(FaultSpec {
                kind: FAULT_CRASH,
                operation_id: "op-crash",
                diagnostic: "dispatch-crash",
            })],
            commands: vec![command("op-crash")],
            expected_decision: PASS_DECISION,
        }),
    ]
}

pub(super) fn composite_quorum_cases() -> Vec<CompositeFaultCase> {
    let mut partitioned_quorum = command("op-partition-quorum");
    partitioned_quorum.requires_quorum = true;
    let mut pressure_quorum = command("op-pressure-quorum");
    pressure_quorum.requires_quorum = true;
    let cases = vec![
        composite_case(CompositeCaseSpec {
            case_id: "partition-with-stale-evidence",
            invariant_name: "partitioned quorum denies stale evidence",
            faults: vec![
                fault(FaultSpec {
                    kind: FAULT_PARTITION,
                    operation_id: "op-partition-quorum",
                    diagnostic: "minority-partition",
                }),
                fault(FaultSpec {
                    kind: FAULT_STALE_EVIDENCE,
                    operation_id: "op-partition-quorum",
                    diagnostic: "stale-ledger",
                }),
            ],
            commands: vec![partitioned_quorum],
            expected_decision: DENY_DECISION,
        }),
        composite_case(CompositeCaseSpec {
            case_id: "resource-pressure-during-quorum",
            invariant_name: "resource pressure denies before quorum side effects",
            faults: vec![fault(FaultSpec {
                kind: FAULT_RESOURCE_PRESSURE,
                operation_id: "op-pressure-quorum",
                diagnostic: "budget-pressure",
            })],
            commands: vec![pressure_quorum],
            expected_decision: DENY_DECISION,
        }),
    ];
    debug_assert_eq!(cases.len(), 2);
    debug_assert!(cases.iter().all(|c| c.expected_decision == DENY_DECISION));
    cases
}

pub(super) fn promotion_input() -> GeneratedCasePromotionInput {
    GeneratedCasePromotionInput {
        case_id: "generated-partition-stale".to_string(),
        invariant_name: "partitioned stale evidence denies".to_string(),
        seed_ref: local_ref("seed"),
        topology_ref: local_ref("topology"),
        scheduler_ref: local_ref("scheduler"),
        fault_plan_ref: local_ref("fault-plan"),
        command_refs: vec![local_ref("command")],
        replay_ref: local_ref("replay"),
        diagnostic_refs: vec![local_ref("diagnostic")],
        profile_eligibility: vec![PROFILE_PROTOCOL.to_string()],
        traceability_refs: vec![local_ref("traceability")],
        retry_attempts: 0,
        variance_refs: vec![local_ref("variance:none")],
        cost_class: COST_FAST.to_string(),
        release_review_status: RELEASE_REQUIRED.to_string(),
        diagnostic_only: false,
        caveats: vec!["promotion evidence remains simulation scoped".to_string()],
    }
}

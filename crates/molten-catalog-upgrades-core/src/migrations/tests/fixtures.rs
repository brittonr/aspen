//! The inputs of the parity capture (`src/parity_capture/upgrades.rs` at `molten` commit
//! 493563368), rebuilt on the kernel.

use std::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The strict Octet source-gate validation ref the capture's gate fixture produced for the subject
/// of session `parity-upgrade` over the parity old and new refs.
pub(super) const PARITY_VALIDATION_REF: &str =
    "blake3:f870ba6d94d99d42abf56334cb4b31fe981f504c22323ad42894547f490d25f1";

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("upgrade-test-ref", vec![string(label)]))
}

pub(super) fn old() -> String {
    test_ref("parity-old")
}

pub(super) fn new() -> String {
    test_ref("parity-new")
}

pub(super) fn both() -> (Option<String>, Option<String>) {
    (Some(old()), Some(new()))
}

/// A source-gate port that answers every receipt with one recorded verdict.
pub(super) struct FixedGate {
    pub(super) validation_ref: String,
    pub(super) is_pass: bool,
    pub(super) subjects: Vec<String>,
}

impl FixedGate {
    pub(super) fn passing(validation_ref: &str) -> Self {
        Self {
            validation_ref: validation_ref.to_string(),
            is_pass: true,
            subjects: Vec::new(),
        }
    }
}

impl SourceGatePort<PackedValue> for FixedGate {
    type Error = KernelError;

    fn validate_source_gate(
        &mut self,
        subject_ref: &str,
        _receipt: &PackedValue,
    ) -> Result<SourceGateVerdict, KernelError> {
        self.subjects.push(subject_ref.to_string());
        Ok(SourceGateVerdict {
            validation_ref: self.validation_ref.clone(),
            is_pass: self.is_pass,
        })
    }
}

/// Task completion from a fixed set of completed task ids.
pub(super) struct Completed(pub(super) BTreeSet<&'static str>);

impl TaskCompletion for Completed {
    type Error = KernelError;

    fn is_complete(&mut self, task_id: &str) -> Result<bool, KernelError> {
        Ok(self.0.contains(task_id))
    }
}

pub(super) struct TaskSpec<'a> {
    pub(super) task_id: &'a str,
    pub(super) kind: &'a str,
}

pub(super) struct PlanPin<'a> {
    pub(super) validation_ref: &'a str,
    pub(super) expected_ref: &'a str,
}

pub(super) struct ReceiptTaskContext<'a> {
    pub(super) task_id: &'a str,
    pub(super) snapshot_ref: &'a str,
}

pub(super) fn task(
    spec: TaskSpec<'_>,
    refs: (Option<String>, Option<String>),
    pre: &[&str],
    post: &[&str],
) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: spec.task_id.to_string(),
        kind: spec.kind.to_string(),
        subject: format!("{}-subject", spec.task_id),
        from_ref: refs.0,
        to_ref: refs.1,
        precondition_refs: pre.iter().map(|label| test_ref(label)).collect(),
        postcondition_refs: post.iter().map(|label| test_ref(label)).collect(),
        reversible: !matches!(spec.kind, "migrate-storage" | "cleanup"),
    }
}

/// A gate receipt the port never reads.
pub(super) fn gate_receipt() -> PackedValue {
    record("octet-gate-receipt-stand-in", Vec::new())
}

pub(super) fn plan_input(tasks: Vec<UpgradeTaskInput>, rollback_refs: Vec<String>) -> UpgradePlanInput {
    UpgradePlanInput {
        session_id: "parity-upgrade".to_string(),
        reason: "parity surfaces".to_string(),
        summary: "pin upgrade plan, task, and receipt values".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![new(), old()],
        impact_refs: vec![old()],
        tasks,
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![old()],
            new_refs: vec![new()],
            expires_at: Some(64),
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs,
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("review-evidence")],
        source_gate_receipt_values: vec![gate_receipt()],
    }
}

pub(super) fn surface_tasks() -> Vec<UpgradeTaskInput> {
    vec![
        task(
            TaskSpec {
                task_id: "artifact",
                kind: "replace-artifact",
            },
            both(),
            &["artifact-review"],
            &[],
        ),
        task(
            TaskSpec {
                task_id: "schema",
                kind: "migrate-schema",
            },
            both(),
            &["schema-policy"],
            &["schema-receipt"],
        ),
        task(
            TaskSpec {
                task_id: "policy",
                kind: "update-policy",
            },
            both(),
            &["policy-evidence"],
            &[],
        ),
        task(
            TaskSpec {
                task_id: "bridge",
                kind: "install-protocol-bridge",
            },
            both(),
            &[],
            &["bridge-gate"],
        ),
        task(
            TaskSpec {
                task_id: "docs",
                kind: "update-docs",
            },
            (None, None),
            &[],
            &[],
        ),
        task(
            TaskSpec {
                task_id: "transcript",
                kind: "transcript-rerun",
            },
            (None, None),
            &["replay-pass"],
            &[],
        ),
        task(
            TaskSpec {
                task_id: "cutover",
                kind: "cutover",
            },
            both(),
            &[],
            &[],
        ),
    ]
}

/// Builds the plan with the recorded validation ref, asserts its ref, and parses it back.
pub(super) fn pinned_plan(input: &UpgradePlanInput, pin: PlanPin<'_>) -> UpgradePlan {
    let value =
        crate::migrations::upgrade_plan_value(input, &mut FixedGate::passing(pin.validation_ref)).expect("plan value");
    assert_eq!(canonical_hash(&value), pin.expected_ref);
    crate::migrations::parse_upgrade_plan(&value).expect("parse plan")
}

/// The ref of the receipt executing `ctx.task_id`; a denial binds the recorded state snapshot ref
/// before and after.
pub(super) fn task_receipt_ref(plan: &UpgradePlan, ctx: ReceiptTaskContext<'_>, mut outcome: TaskOutcome) -> String {
    let task = plan.task(ctx.task_id).expect("task");
    let mut refs = crate::migrations::task_refs(task);
    let operation = if task.kind == "cutover" {
        "cutover"
    } else {
        task.kind.as_str()
    };
    crate::migrations::bind_denial_boundary(
        crate::migrations::DenialBoundaryContext {
            operation,
            before_state_ref: ctx.snapshot_ref,
        },
        &mut outcome,
        &mut refs,
        || Ok::<_, KernelError>(ctx.snapshot_ref.to_string()),
    )
    .expect("denial boundary");
    let ref_hash =
        canonical_hash(&crate::migrations::task_receipt_value(plan, task, &outcome, &refs).expect("receipt"));
    assert!(!operation.is_empty());
    assert!(!ref_hash.is_empty());
    ref_hash
}

/// The task's own outcome, for the kinds decided from the task alone.
pub(super) fn decided(plan: &UpgradePlan, task_id: &str) -> TaskOutcome {
    let task = plan.task(task_id).expect("task");
    match crate::migrations::resolve_task(task).expect("resolve") {
        crate::migrations::TaskResolution::Decided(outcome) => outcome,
        other => panic!("{task_id} is not decided by the task alone: {other:?}"),
    }
}

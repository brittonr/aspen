// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Forged links for the deny-row tables: a passing chain's records re-encoded with one edit and
//! stored under their own references, so each row breaks exactly the link it names.

use super::*;
use crate::holds::verdict::*;

/// A passing flow and the receipt and tombstone its apply binds.
pub(super) struct Base {
    pub(super) flow: Flow,
    pub(super) receipt: Receipt,
    pub(super) tombstone: Tombstone,
}

/// The references of a receipt, tombstone, and apply stored as one consistent chain.
pub(super) struct Relinked {
    pub(super) apply_ref: String,
    pub(super) receipt_ref: String,
    pub(super) tombstone_ref: String,
}

pub(super) fn passing_base(label: &str) -> (Fixture, Base) {
    let mut fixture = remote_fixture(label);
    let flow = passing_flow(&mut fixture);
    let receipt_ref = flow.apply.retention_receipt_ref.as_deref().expect("receipt ref");
    let receipt = read_receipt(&fixture.store, receipt_ref).expect("receipt");
    let tombstone_ref = flow.apply.tombstone_ref.as_deref().expect("tombstone ref");
    let tombstone = read_tombstone(&fixture.store, tombstone_ref).expect("tombstone");
    let base = Base {
        flow,
        receipt,
        tombstone,
    };
    (fixture, base)
}

/// Stores the base receipt with `edit` applied; the policy field is the evidence's policy.
pub(super) fn store_receipt(
    store: &mut MemoryStore,
    base: &Base,
    edit: impl FnOnce(&mut ReceiptBuildInput<'_>),
) -> String {
    let receipt = &base.receipt;
    let mut input = ReceiptBuildInput {
        decision: &receipt.decision,
        action: &receipt.action,
        object_ref: &receipt.object_ref,
        object_kind: &receipt.object_kind,
        retention_class: &receipt.retention_class,
        requester_ref: &receipt.requester_ref,
        index_ref: &receipt.index_ref,
        pin_refs: &receipt.pin_refs,
        retained_refs: &receipt.retained_refs,
        remote_refs: &receipt.remote_refs,
        policy_refs: &base.flow.plan.evidence.policy_refs,
        evidence_refs: &[],
        tombstone_ref: receipt.tombstone_ref.as_deref(),
        diagnostics: &receipt.diagnostics,
    };
    edit(&mut input);
    let forged = build_receipt(input).expect("forged receipt");
    let inserted = store.insert(Directory::Receipts, &forged.value);
    debug_assert!(inserted.starts_with("blake3:"));
    debug_assert_eq!(inserted, forged.receipt_ref);
    inserted
}

pub(super) fn store_tombstone<'a>(
    store: &mut MemoryStore,
    base: &'a Base,
    edit: impl FnOnce(&mut TombstoneBuildInput<'a>),
) -> String {
    let tombstone = &base.tombstone;
    let mut input = TombstoneBuildInput {
        object_ref: &tombstone.object_ref,
        object_kind: &tombstone.object_kind,
        retention_class: &tombstone.retention_class,
        action: &tombstone.action,
        receipt_ref: &tombstone.receipt_ref,
        policy_refs: &tombstone.policy_refs,
        evidence_refs: &tombstone.evidence_refs,
    };
    edit(&mut input);
    let forged = build_tombstone(input).expect("forged tombstone");
    store.insert(Directory::Tombstones, &forged.value)
}

pub(super) fn store_apply<'a>(
    store: &mut MemoryStore,
    apply: &'a GcApply,
    edit: impl FnOnce(&mut ApplyValueInput<'a>),
) -> String {
    let mut input = ApplyValueInput {
        decision: &apply.decision,
        subsystem: &apply.subsystem,
        action: &apply.action,
        object_ref: &apply.object_ref,
        object_kind: &apply.object_kind,
        retention_class: &apply.retention_class,
        requester_ref: apply.requester_ref.as_deref(),
        plan_ref: &apply.plan_ref,
        recomputed_plan_ref: &apply.recomputed_plan_ref,
        retention_receipt_ref: apply.retention_receipt_ref.as_deref(),
        tombstone_ref: apply.tombstone_ref.as_deref(),
        admission_refs: &apply.admission_refs,
        diagnostics: &apply.diagnostics,
    };
    edit(&mut input);
    store.insert(Directory::GcApplies, &apply_value(&input).expect("forged apply"))
}

pub(super) fn store_execution<'a>(
    store: &mut MemoryStore,
    execution: &'a GcExecutionGate,
    edit: impl FnOnce(&mut ExecutionGateValueInput<'a>),
) -> String {
    let mut input = ExecutionGateValueInput {
        decision: &execution.decision,
        subsystem: &execution.subsystem,
        action: &execution.action,
        object_ref: &execution.object_ref,
        object_kind: &execution.object_kind,
        retention_class: &execution.retention_class,
        apply_ref: execution.apply_ref.as_deref(),
        plan_ref: execution.plan_ref.as_deref(),
        recomputed_plan_ref: execution.recomputed_plan_ref.as_deref(),
        retention_receipt_ref: execution.retention_receipt_ref.as_deref(),
        tombstone_ref: execution.tombstone_ref.as_deref(),
        diagnostics: &execution.diagnostics,
    };
    edit(&mut input);
    store.insert(Directory::GcExecutes, &execution_gate_value(&input).expect("forged execution"))
}

/// Stores the base plan's recomputation under `subsystem` with `evidence`.
pub(super) fn store_plan(
    store: &mut MemoryStore,
    base: &Base,
    subsystem: &str,
    evidence: &DestructiveEvidence,
) -> String {
    let plan = &base.flow.plan;
    let replanned = plan_gc(&*store, &GcPlanInput {
        subsystem,
        object_ref: &plan.object_ref,
        object_kind: &plan.object_kind,
        retention_class: &plan.retention_class,
        action: &plan.action,
        evidence,
    })
    .expect("replanned");
    store.insert(Directory::GcPlans, &replanned.value)
}

/// Stores the base receipt with `edit`, then a tombstone and an apply relinked to cite it.
pub(super) fn relink_receipt(
    store: &mut MemoryStore,
    base: &Base,
    edit: impl FnOnce(&mut ReceiptBuildInput<'_>),
) -> Relinked {
    let receipt_ref = store_receipt(store, base, edit);
    let tombstone_ref = store_tombstone(store, base, |input| input.receipt_ref = &receipt_ref);
    let apply_ref = store_apply(store, &base.flow.apply, |input| {
        input.retention_receipt_ref = Some(&receipt_ref);
        input.tombstone_ref = Some(&tombstone_ref);
    });
    Relinked {
        apply_ref,
        receipt_ref,
        tombstone_ref,
    }
}

/// Stores the base tombstone with `edit`, then an apply relinked to cite it.
pub(super) fn relink_tombstone<'a>(
    store: &mut MemoryStore,
    base: &'a Base,
    edit: impl FnOnce(&mut TombstoneBuildInput<'a>),
) -> Relinked {
    let tombstone_ref = store_tombstone(store, base, edit);
    let apply_ref = store_apply(store, &base.flow.apply, |input| input.tombstone_ref = Some(&tombstone_ref));
    Relinked {
        apply_ref,
        receipt_ref: base.receipt.receipt_ref.clone(),
        tombstone_ref,
    }
}

/// Stores an execution gate citing every link of `links`, the base gate otherwise.
pub(super) fn execution_citing(store: &mut MemoryStore, base: &Base, links: &Relinked) -> String {
    store_execution(store, &base.flow.execution, |input| {
        input.apply_ref = Some(&links.apply_ref);
        input.retention_receipt_ref = Some(&links.receipt_ref);
        input.tombstone_ref = Some(&links.tombstone_ref);
    })
}

//! GC plans, applies, execution gates, and audits against the capability store.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

#[derive(Debug, Clone, Copy)]
pub struct GcPlanInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub subsystem: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub evidence: &'a molten_retention_core::screen::dossier::DestructiveEvidence,
}

#[derive(Debug, Clone, Copy)]
pub struct GcApplyFromPlanInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub plan_ref: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct GcExecutionGateInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub apply_ref: Option<&'a str>,
}

#[derive(Debug, Clone, Copy)]
pub struct GcAuditInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub execution_ref: &'a str,
}

fn open(root: &std::path::Path) -> crate::failures::Result<super::super::CapabilityRetentionRoot> {
    super::super::stockroom::open_capability_retention_root(root)
}

fn write(
    root: &super::super::CapabilityRetentionRoot,
    directory: molten_retention_core::port::Directory,
    reference: &str,
    value: &molten_preserves_core::model::PackedValue,
) -> crate::failures::Result<()> {
    super::super::stockroom::write_artifact(root, directory, reference, value)
}

pub fn store_gc_plan(input: GcPlanInput<'_>) -> crate::failures::Result<molten_retention_core::sweep::draft::GcPlan> {
    let root = open(input.root)?;
    store_gc_plan_with_root(GcPlanInput {
        root: &root,
        subsystem: input.subsystem,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        evidence: input.evidence,
    })
}

pub fn store_gc_plan_with_root(
    input: GcPlanInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::sweep::draft::GcPlan> {
    super::super::stockroom::ensure_store(input.root)?;
    let request = molten_retention_core::sweep::draft::GcPlanInput {
        subsystem: input.subsystem,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        evidence: input.evidence,
    };
    let plan = molten_retention_core::sweep::draft::plan_gc(&super::super::stockroom::Shelf(input.root), &request)?;
    write(input.root, molten_retention_core::port::Directory::GcPlans, &plan.plan_ref, &plan.value)?;
    Ok(plan)
}

pub fn apply_gc_plan(
    input: GcApplyFromPlanInput<'_>,
) -> crate::failures::Result<molten_retention_core::sweep::commit::GcApply> {
    let root = open(input.root)?;
    apply_gc_plan_with_root(GcApplyFromPlanInput {
        root: &root,
        plan_ref: input.plan_ref,
    })
}

/// Recomputes the plan, admits the evidence, and evaluates retention before persisting, in the
/// order the steps happened: recomputed plan, retention receipt, tombstone, apply receipt.
pub fn apply_gc_plan_with_root(
    input: GcApplyFromPlanInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::sweep::commit::GcApply> {
    super::super::stockroom::ensure_store(input.root)?;
    let store = super::super::stockroom::Shelf(input.root);
    let outcome = molten_retention_core::sweep::commit::apply_gc_plan(&store, input.plan_ref)?;
    let recomputed = &outcome.recomputed;
    write(input.root, molten_retention_core::port::Directory::GcPlans, &recomputed.plan_ref, &recomputed.value)?;
    if let Some(evaluation) = outcome.evaluation.as_ref() {
        let receipt = &evaluation.receipt;
        write(input.root, molten_retention_core::port::Directory::Receipts, &receipt.receipt_ref, &receipt.value)?;
        if let Some(tombstone) = evaluation.tombstone.as_ref() {
            let tombstones = molten_retention_core::port::Directory::Tombstones;
            write(input.root, tombstones, &tombstone.tombstone_ref, &tombstone.value)?;
        }
    }
    let apply = outcome.apply;
    write(input.root, molten_retention_core::port::Directory::GcApplies, &apply.apply_ref, &apply.value)?;
    Ok(apply)
}

pub fn store_gc_execution_gate(
    input: GcExecutionGateInput<'_>,
) -> crate::failures::Result<molten_retention_core::sweep::launch::GcExecutionGate> {
    let root = open(input.root)?;
    store_gc_execution_gate_with_root(GcExecutionGateInput {
        root: &root,
        subsystem: input.subsystem,
        action: input.action,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        apply_ref: input.apply_ref,
    })
}

pub fn store_gc_execution_gate_with_root(
    input: GcExecutionGateInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::sweep::launch::GcExecutionGate> {
    super::super::stockroom::ensure_store(input.root)?;
    let request = molten_retention_core::sweep::launch::GcExecutionGateInput {
        subsystem: input.subsystem,
        action: input.action,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        apply_ref: input.apply_ref,
    };
    let store = super::super::stockroom::Shelf(input.root);
    let gate = molten_retention_core::sweep::launch::gate_gc_execution(&store, &request)?;
    write(input.root, molten_retention_core::port::Directory::GcExecutes, &gate.execution_ref, &gate.value)?;
    Ok(gate)
}

pub fn audit_gc_execution(
    input: GcAuditInput<'_>,
) -> crate::failures::Result<molten_retention_core::sweep::trail::GcAudit> {
    let root = open(input.root)?;
    audit_gc_execution_with_root(GcAuditInput {
        root: &root,
        execution_ref: input.execution_ref,
    })
}

pub fn audit_gc_execution_with_root(
    input: GcAuditInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::sweep::trail::GcAudit> {
    super::super::stockroom::ensure_store(input.root)?;
    let store = super::super::stockroom::Shelf(input.root);
    let audit = molten_retention_core::sweep::trail::audit_gc_execution(&store, input.execution_ref)?;
    write(input.root, molten_retention_core::port::Directory::GcAudits, &audit.audit_ref, &audit.value)?;
    Ok(audit)
}

//! Stored-artifact readers over the capability store, checked against their references.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

fn open(root: &std::path::Path) -> crate::failures::Result<super::super::CapabilityRetentionRoot> {
    super::super::stockroom::open_capability_retention_root(root)
}

pub fn read_gc_plan(
    root: &std::path::Path,
    plan_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::draft::GcPlan> {
    read_gc_plan_with_root(&open(root)?, plan_ref)
}

pub fn read_gc_plan_with_root(
    root: &super::super::CapabilityRetentionRoot,
    plan_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::draft::GcPlan> {
    Ok(molten_retention_core::sweep::draft::read_gc_plan(&super::super::stockroom::Shelf(root), plan_ref)?)
}

pub fn read_gc_apply(
    root: &std::path::Path,
    apply_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::commit::GcApply> {
    read_gc_apply_with_root(&open(root)?, apply_ref)
}

pub fn read_gc_apply_with_root(
    root: &super::super::CapabilityRetentionRoot,
    apply_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::commit::GcApply> {
    Ok(molten_retention_core::sweep::commit::read_gc_apply(
        &super::super::stockroom::Shelf(root),
        apply_ref,
    )?)
}

pub fn read_gc_execution_gate(
    root: &std::path::Path,
    execution_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::launch::GcExecutionGate> {
    read_gc_execution_gate_with_root(&open(root)?, execution_ref)
}

pub fn read_gc_execution_gate_with_root(
    root: &super::super::CapabilityRetentionRoot,
    execution_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::launch::GcExecutionGate> {
    Ok(molten_retention_core::sweep::launch::read_gc_execution_gate(
        &super::super::stockroom::Shelf(root),
        execution_ref,
    )?)
}

pub fn read_gc_audit(
    root: &std::path::Path,
    audit_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::trail::GcAudit> {
    read_gc_audit_with_root(&open(root)?, audit_ref)
}

pub fn read_gc_audit_with_root(
    root: &super::super::CapabilityRetentionRoot,
    audit_ref: &str,
) -> crate::failures::Result<molten_retention_core::sweep::trail::GcAudit> {
    Ok(molten_retention_core::sweep::trail::read_gc_audit(
        &super::super::stockroom::Shelf(root),
        audit_ref,
    )?)
}

pub fn read_receipt(
    root: &std::path::Path,
    receipt_ref: &str,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Receipt> {
    read_receipt_with_root(&open(root)?, receipt_ref)
}

pub fn read_receipt_with_root(
    root: &super::super::CapabilityRetentionRoot,
    receipt_ref: &str,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Receipt> {
    Ok(molten_retention_core::holds::verdict::read_receipt(
        &super::super::stockroom::Shelf(root),
        receipt_ref,
    )?)
}

pub fn read_tombstone(
    root: &std::path::Path,
    tombstone_ref: &str,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Tombstone> {
    read_tombstone_with_root(&open(root)?, tombstone_ref)
}

pub fn read_tombstone_with_root(
    root: &super::super::CapabilityRetentionRoot,
    tombstone_ref: &str,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Tombstone> {
    Ok(molten_retention_core::holds::verdict::read_tombstone(
        &super::super::stockroom::Shelf(root),
        tombstone_ref,
    )?)
}

const WORLD_DISTRIBUTION_SUBSYSTEM: &str = "world-distribution";

pub struct KeepHandoffInput<'a> {
    pub retention_root: &'a std::path::Path,
    pub report: &'a molten_core::world_distribution::ReplicaKeepReport,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub existing_evidence: &'a crate::custody::DestructiveEvidence,
}

#[derive(Debug, Clone)]
pub struct KeepHandoff {
    pub report: super::CanonicalReplicaEntry,
    pub plan: crate::custody::GcPlan,
    pub report_granted_deletion_authority: bool,
}

// r[impl molten.world_distribution.gc_boundary]
pub fn handoff_replica_keep(input: KeepHandoffInput<'_>) -> crate::failures::Result<KeepHandoff> {
    let report = super::canonical_retention_report(input.report)?;
    let mut evidence = input.existing_evidence.clone();
    evidence.retained_refs.extend(input.report.retained_refs.iter().cloned());
    evidence.remote_refs.extend(input.report.remote_refs.iter().cloned());
    evidence.evidence_refs.extend(input.report.evidence_refs.iter().cloned());
    evidence.evidence_refs.push(report.record_ref.clone());
    evidence.reference_index_refs.push(report.record_ref.clone());
    evidence.remote_gc_refs.extend(input.report.unresolved_remote.iter().cloned());
    evidence.is_reference_index_complete =
        evidence.is_reference_index_complete && input.report.reference_index_complete;
    evidence.retained_refs = normalize_refs(std::mem::take(&mut evidence.retained_refs));
    evidence.remote_refs = normalize_refs(std::mem::take(&mut evidence.remote_refs));
    evidence.evidence_refs = normalize_refs(std::mem::take(&mut evidence.evidence_refs));
    evidence.reference_index_refs = normalize_refs(std::mem::take(&mut evidence.reference_index_refs));
    evidence.remote_gc_refs = normalize_refs(std::mem::take(&mut evidence.remote_gc_refs));
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root: input.retention_root,
        subsystem: WORLD_DISTRIBUTION_SUBSYSTEM,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        evidence: &evidence,
    })?;
    debug_assert!(!report.record_ref.is_empty());
    debug_assert!(evidence.evidence_refs.binary_search(&report.record_ref).is_ok());
    Ok(KeepHandoff {
        report,
        plan,
        report_granted_deletion_authority: false,
    })
}

fn normalize_refs(mut references: Vec<String>) -> Vec<String> {
    references.sort();
    references.dedup();
    references
}

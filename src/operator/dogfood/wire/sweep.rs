use super::super::*;

pub(in super::super) fn run_gc_workflow(input: GcWorkflowInput<'_>) -> Result<GcRun> {
    let object_ref = dogfood_ref("retention-object")?;
    let requester_ref = dogfood_ref("retention-requester")?;
    let peer_ref = dogfood_ref("retention-peer")?;
    let remote_ref = dogfood_ref("retention-remote-cache")?;
    let remote_refs = vec![remote_ref.clone()];
    let seed = GcSeed {
        root: input.root,
        object_ref: &object_ref,
        requester_ref: &requester_ref,
        peer_ref: &peer_ref,
        remote_ref: &remote_ref,
        remote_refs: &remote_refs,
        object_kind: "chunk",
        class: crate::custody::CLASS_DURABLE_VALUE,
        action: crate::custody::ACTION_DELETE,
    };
    let admissions = gc_admissions(seed)?;
    let flow = gc_flow(input, seed, &admissions.evidence)?;
    let ledger_import_refs = import_gc_values(input.ledger_root, &admissions, &flow)?;
    let (mcp_call, catalog_receipt_ref) = gc_catalog(input.registry_root, input.ledger_root, seed.object_ref)?;
    let bundle_diagnostics = gc_bundle_diagnostics(&flow)?;
    let artifact_refs = gc_artifact_refs(&admissions, &flow, &mcp_call.response_ref, ledger_import_refs);
    Ok(finish_gc_run(GcFinishInput {
        object_ref,
        flow,
        mcp_call,
        catalog_receipt_ref,
        artifact_refs,
        bundle_diagnostics,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct GcSeed<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) object_ref: &'a str,
    pub(in super::super) requester_ref: &'a str,
    pub(in super::super) peer_ref: &'a str,
    pub(in super::super) remote_ref: &'a str,
    pub(in super::super) remote_refs: &'a [String],
    pub(in super::super) object_kind: &'a str,
    pub(in super::super) class: &'a str,
    pub(in super::super) action: &'a str,
}

pub(in super::super) struct GcAdmissions {
    pub(in super::super) policy: crate::custody::EvidenceAdmission,
    pub(in super::super) authority: crate::custody::EvidenceAdmission,
    pub(in super::super) support: crate::custody::EvidenceAdmission,
    pub(in super::super) index: crate::custody::EvidenceAdmission,
    pub(in super::super) remote_gc: crate::custody::EvidenceAdmission,
    pub(in super::super) clearance: crate::custody::RemoteGcClearance,
    pub(in super::super) evidence: crate::custody::DestructiveEvidence,
}

pub(in super::super) struct GcFlow {
    pub(in super::super) plan: crate::custody::GcPlan,
    pub(in super::super) apply: crate::custody::GcApply,
    pub(in super::super) execution: crate::custody::GcExecutionGate,
    pub(in super::super) audit: crate::custody::GcAudit,
    pub(in super::super) explain: crate::custody::CandidateExplain,
    pub(in super::super) bundle: crate::custody::CandidateBundle,
    pub(in super::super) profile: crate::custody::CandidateBundleProfile,
    pub(in super::super) verify: crate::custody::CandidateBundleVerify,
}

pub(in super::super) struct GcFinishInput {
    pub(in super::super) object_ref: String,
    pub(in super::super) flow: GcFlow,
    pub(in super::super) mcp_call: crate::inventory_api::Call,
    pub(in super::super) catalog_receipt_ref: String,
    pub(in super::super) artifact_refs: Vec<String>,
    pub(in super::super) bundle_diagnostics: Vec<String>,
}

pub(in super::super) fn store_gc_fixture(
    seed: GcSeed<'_>,
    kind: &str,
    label: Context<'_>,
    remote_refs: &[String],
) -> Result<crate::custody::EvidenceAdmission> {
    store_retention_admission_fixture(RetentionAdmissionFixtureInput {
        root: seed.root,
        kind,
        label: label.0,
        requester_ref: seed.requester_ref,
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        action: seed.action,
        remote_refs,
    })
}

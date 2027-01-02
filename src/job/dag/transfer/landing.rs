//! Loopback sync: install the plan's missing closure refs into the target registry in dependency
//! order, each only after provenance admits it, and bind the outcome in a `job-sync-receipt-v1`.

#[derive(Debug, Clone, Copy)]
pub struct SyncLoopbackInput<'a> {
    pub source_registry: &'a super::super::FilePath,
    pub target_registry: &'a super::super::FilePath,
    pub request_value: &'a super::super::IoValue,
    pub provenance_values: &'a [super::super::IoValue],
    pub build_verification_values: &'a [super::super::IoValue],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSyncLoopback {
    pub receipt_ref: String,
    pub plan: super::super::JobSyncPlan,
    pub decision: String,
    pub installed_refs: Vec<String>,
    pub already_present_refs: Vec<String>,
    pub provenance_receipt_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub receipt_value: super::super::IoValue,
}

const DIAGNOSTICS: &str = "job sync diagnostics";

struct SyncInstallCandidate {
    artifact_ref: String,
    source: crate::objects::ArtifactRecord,
    payload: super::super::IoValue,
}

#[derive(Default)]
struct CandidateSelection {
    install_candidates: Vec<SyncInstallCandidate>,
    already_present_refs: Vec<String>,
    provenance_receipt_refs: Vec<String>,
    diagnostics: Vec<String>,
}

/// Read a missing artifact from the source and admit it as an install candidate when provenance
/// passes; otherwise record the denial and its diagnostics.
fn vet_missing(
    input: &SyncLoopbackInput<'_>,
    artifact_ref: String,
    selection: &mut CandidateSelection,
) -> super::super::Result<()> {
    let source = crate::objects::read_artifact(input.source_registry, &artifact_ref)?;
    let payload = crate::objects::read_payload(input.source_registry, &artifact_ref)?;
    let provenance = crate::lineage_meta::evaluate(&crate::lineage_meta::EvaluationInput {
        operation: "remote-sync-install",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: input.provenance_values,
        build_verification_values: input.build_verification_values,
        prior_diagnostics: &[],
    })?;
    super::super::bridge::fields::push_bounded(
        &mut selection.provenance_receipt_refs,
        provenance.receipt_ref.clone(),
        super::super::bridge::fields::MAX_JOB_REFS,
        "job sync provenance receipt refs",
    )?;
    if provenance.decision == "pass" {
        let candidate = SyncInstallCandidate {
            artifact_ref,
            source,
            payload,
        };
        return super::super::bridge::fields::push_bounded(
            &mut selection.install_candidates,
            candidate,
            super::super::bridge::fields::MAX_JOB_REFS,
            "job sync install candidates",
        );
    }
    super::super::bridge::fields::push_bounded(
        &mut selection.diagnostics,
        format!("job sync provenance denied artifact {} with receipt {}", artifact_ref, provenance.receipt_ref),
        super::super::bridge::fields::MAX_JOB_REFS,
        DIAGNOSTICS,
    )?;
    for diagnostic in provenance.diagnostics {
        super::super::bridge::fields::push_bounded(
            &mut selection.diagnostics,
            diagnostic,
            super::super::bridge::fields::MAX_JOB_REFS,
            DIAGNOSTICS,
        )?;
    }
    debug_assert_ne!(provenance.decision, "pass");
    debug_assert!(!selection.diagnostics.is_empty());
    Ok(())
}

fn collect_candidates(
    input: &SyncLoopbackInput<'_>,
    plan: &super::super::JobSyncPlan,
    ordered_refs: Vec<String>,
) -> super::super::Result<CandidateSelection> {
    let missing = plan.missing_refs.iter().collect::<super::super::OrderedSet<_>>();
    let mut selection = CandidateSelection::default();
    for artifact_ref in ordered_refs {
        if missing.contains(&artifact_ref) {
            vet_missing(input, artifact_ref, &mut selection)?;
            continue;
        }
        super::super::bridge::fields::push_bounded(
            &mut selection.already_present_refs,
            artifact_ref,
            super::super::bridge::fields::MAX_JOB_REFS,
            "job sync already-present refs",
        )?;
    }
    Ok(selection)
}

/// Install one candidate into the target registry and check the installed record is the source's.
fn install_candidate(
    target_registry: &super::super::FilePath,
    request: &super::super::JobSyncRequest,
    candidate: SyncInstallCandidate,
) -> super::super::Result<String> {
    let SyncInstallCandidate {
        artifact_ref,
        source,
        payload,
    } = candidate;
    let capability_refs = if request.capability_refs.is_empty() {
        vec![super::super::bridge::fields::local_ref(
            "job-sync-capability",
            crate::codec::FieldLabel(&request.request_ref),
        )]
    } else {
        request.capability_refs.clone()
    };
    let installed = crate::objects::install_artifact(target_registry, &crate::objects::ArtifactInstallInput {
        kind: source.kind,
        payload,
        schema_refs: source.schema_refs,
        dependency_refs: source.dependency_refs,
        effect_manifest_ref: source.effect_manifest_ref,
        policy_refs: source.policy_refs,
        evidence_refs: source.evidence_refs,
        installer_ref: super::super::bridge::fields::local_ref(
            "job-sync-installer",
            crate::codec::FieldLabel(&request.request_ref),
        ),
        capability_refs,
    })?;
    if installed.decision != "pass" || installed.artifact_ref != artifact_ref {
        return Err(super::super::Failure::invalid_harness(format!(
            "job sync install mismatch for {}: decision={} installed={}",
            artifact_ref, installed.decision, installed.artifact_ref
        )));
    }
    let target = crate::objects::read_artifact(target_registry, &artifact_ref)?;
    if target.value != source.value {
        return Err(super::super::Failure::invalid_harness(format!(
            "job sync target artifact {artifact_ref} differs from source"
        )));
    }
    debug_assert_eq!(installed.artifact_ref, artifact_ref);
    debug_assert_eq!(target.value, source.value);
    Ok(artifact_ref)
}

fn apply_candidates(
    target_registry: &super::super::FilePath,
    request: &super::super::JobSyncRequest,
    candidates: Vec<SyncInstallCandidate>,
) -> super::super::Result<Vec<String>> {
    let mut installed_refs = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let artifact_ref = install_candidate(target_registry, request, candidate)?;
        super::super::bridge::fields::push_bounded(
            &mut installed_refs,
            artifact_ref,
            super::super::bridge::fields::MAX_JOB_REFS,
            "job sync installed refs",
        )?;
    }
    Ok(installed_refs)
}

pub fn sync_loopback(input: SyncLoopbackInput<'_>) -> super::super::Result<JobSyncLoopback> {
    let plan = super::super::sync_plan_value(input.source_registry, input.target_registry, input.request_value)?;
    let ordered_refs = super::super::transfer::carriage::sync_install_order(input.source_registry, &plan.root_refs)?;
    let CandidateSelection {
        install_candidates,
        already_present_refs,
        provenance_receipt_refs,
        diagnostics,
    } = collect_candidates(&input, &plan, ordered_refs)?;
    let is_clean = diagnostics.is_empty();
    let installed_refs = if is_clean {
        apply_candidates(input.target_registry, &plan.request, install_candidates)?
    } else {
        Vec::new()
    };
    let decision = if is_clean { "pass" } else { "deny" };
    let receipt =
        molten_job_dag_core::outcomes::sync_receipt_value(molten_job_dag_core::outcomes::SyncReceiptValueInput {
            request: &plan.request,
            plan_ref: &plan.plan_ref,
            closure_refs: &plan.closure_refs,
            decision,
            installed_refs: &installed_refs,
            already_present_refs: &already_present_refs,
            provenance_receipt_refs: &provenance_receipt_refs,
            diagnostics: &diagnostics,
        })
        .map_err(super::super::bridge::convert::denied)?;
    let receipt_value = super::super::bridge::convert::shell(receipt)?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(JobSyncLoopback {
        receipt_ref,
        plan,
        decision: decision.to_string(),
        installed_refs,
        already_present_refs,
        provenance_receipt_refs,
        diagnostics,
        receipt_value,
    })
}

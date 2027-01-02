//! Installing a parsed job graph as a `job-dag` artifact in the registry, with its install receipt.

pub const JOB_ARTIFACT_KIND: &str = "job-dag";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInstall {
    pub job_ref: String,
    pub artifact_ref: String,
    pub decision: String,
    pub receipt_value: super::super::IoValue,
    pub artifact_receipt_value: super::super::IoValue,
}

struct PlaceholderRefSpec<'a> {
    kind: &'a str,
    job_ref: &'a str,
}

/// `refs`, or a single local placeholder ref of `kind` for the job when there are none.
fn refs_or_placeholder(refs: &[String], spec: PlaceholderRefSpec<'_>) -> Vec<String> {
    if refs.is_empty() {
        return vec![super::super::bridge::fields::local_ref(
            spec.kind,
            crate::codec::FieldLabel(spec.job_ref),
        )];
    }
    refs.to_vec()
}

fn artifact_input(dag: &super::super::JobDag, stage_deps: &[String]) -> crate::objects::ArtifactInstallInput {
    crate::objects::ArtifactInstallInput {
        kind: JOB_ARTIFACT_KIND.to_string(),
        payload: dag.value.clone(),
        schema_refs: dag.schema_refs.clone(),
        dependency_refs: super::super::bridge::fields::sorted_unique(stage_deps),
        effect_manifest_ref: None,
        policy_refs: refs_or_placeholder(&dag.policy_refs, PlaceholderRefSpec {
            kind: "job-install-policy",
            job_ref: &dag.job_ref,
        }),
        evidence_refs: refs_or_placeholder(&dag.evidence_refs, PlaceholderRefSpec {
            kind: "job-install-evidence",
            job_ref: &dag.job_ref,
        }),
        installer_ref: super::super::bridge::fields::local_ref("job-installer", crate::codec::FieldLabel(&dag.job_ref)),
        capability_refs: vec![super::super::bridge::fields::local_ref(
            "job-install-capability",
            crate::codec::FieldLabel(&dag.job_ref),
        )],
    }
}

pub fn install_job_dag(
    registry_root: &super::super::FilePath,
    value: &super::super::IoValue,
) -> super::super::Result<JobInstall> {
    let dag = super::super::parse_job_dag_value(value)?;
    let stage_deps = dag.nodes.iter().filter_map(|node| node.stage_artifact_ref.clone()).collect::<Vec<_>>();
    let install = crate::objects::install_artifact(registry_root, &artifact_input(&dag, &stage_deps))?;
    let artifact_receipt_ref = crate::codec::canonical_hash(&install.receipt_value)?;
    debug_assert!(!dag.job_ref.is_empty());
    debug_assert!(!artifact_receipt_ref.is_empty());
    let evidence_refs = vec![artifact_receipt_ref];
    let diagnostics = install
        .missing_dependencies
        .iter()
        .map(|reference| format!("missing stage dependency {reference}"))
        .collect::<Vec<_>>();
    let receipt_value =
        super::super::facade::outcomes::job_receipt_value(molten_job_dag_core::outcomes::WorkflowReceiptInput {
            operation: "install",
            decision: &install.decision,
            job_ref: Some(&dag.job_ref),
            request_ref: None,
            stage_id: None,
            input_refs: &stage_deps,
            output_refs: std::slice::from_ref(&install.artifact_ref),
            cache_ref: None,
            effect_refs: &[],
            policy_refs: &install.artifact.policy_refs,
            evidence_refs: &evidence_refs,
            diagnostics: &diagnostics,
            checks: &[
                ("canonical-dag", "pass"),
                ("no-mobile-closures", "pass"),
                ("artifact-registry-install", super::super::bridge::fields::status(install.decision == "pass")),
            ],
        })?;
    Ok(JobInstall {
        job_ref: dag.job_ref,
        artifact_ref: install.artifact_ref,
        decision: install.decision,
        receipt_value,
        artifact_receipt_value: install.receipt_value,
    })
}

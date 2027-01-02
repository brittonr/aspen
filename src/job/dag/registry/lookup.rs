//! Finding installed job graphs in the artifact registry, by job ref or artifact ref, under a
//! registry path or a capability-rooted registry.

/// A registry the job artifacts are listed and read from.
trait ArtifactSource {
    fn job_artifacts(&self) -> super::super::Result<Vec<crate::objects::ArtifactRecord>>;

    fn payload(&self, artifact_ref: &str) -> super::super::Result<super::super::IoValue>;
}

impl ArtifactSource for super::super::FilePath {
    fn job_artifacts(&self) -> super::super::Result<Vec<crate::objects::ArtifactRecord>> {
        crate::objects::list_entries(self, Some(super::super::JOB_ARTIFACT_KIND))
    }

    fn payload(&self, artifact_ref: &str) -> super::super::Result<super::super::IoValue> {
        crate::objects::read_payload(self, artifact_ref)
    }
}

impl ArtifactSource for crate::objects::CapabilityArtifactRoot {
    fn job_artifacts(&self) -> super::super::Result<Vec<crate::objects::ArtifactRecord>> {
        crate::objects::list_entries_with_root(self, Some(super::super::JOB_ARTIFACT_KIND))
    }

    fn payload(&self, artifact_ref: &str) -> super::super::Result<super::super::IoValue> {
        crate::objects::read_payload_with_root(self, artifact_ref)
    }
}

/// The first listed job artifact whose graph or artifact ref is `reference`, with its graph.
fn find_listed(
    registry: &(impl ArtifactSource + ?Sized),
    reference: &str,
) -> super::super::Result<Option<(String, super::super::JobDag)>> {
    for artifact in registry.job_artifacts()? {
        let payload = registry.payload(&artifact.artifact_ref)?;
        let dag = super::super::parse_job_dag_value(&payload)?;
        if dag.job_ref == reference || artifact.artifact_ref == reference {
            return Ok(Some((artifact.artifact_ref, dag)));
        }
    }
    Ok(None)
}

fn artifact_ref_in(registry: &(impl ArtifactSource + ?Sized), job_ref: &str) -> super::super::Result<String> {
    super::super::bridge::fields::validate_ref(job_ref, crate::codec::FieldLabel("job artifact lookup ref"))?;
    find_listed(registry, job_ref)?
        .map(|(artifact_ref, _)| artifact_ref)
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("job artifact {job_ref} not found in registry")))
}

/// The graph stored directly under `reference`, if it reads and parses.
fn direct_dag(registry: &(impl ArtifactSource + ?Sized), reference: &str) -> Option<super::super::JobDag> {
    let payload = registry.payload(reference).ok()?;
    super::super::parse_job_dag_value(&payload).ok()
}

fn dag_in(registry: &(impl ArtifactSource + ?Sized), reference: &str) -> super::super::Result<super::super::JobDag> {
    let missing = || super::super::Failure::invalid_harness(format!("job dag {reference} not found in registry"));
    if super::super::bridge::fields::validate_ref(reference, crate::codec::FieldLabel("job ref")).is_err() {
        return Err(missing());
    }
    if let Some(dag) = direct_dag(registry, reference) {
        return Ok(dag);
    }
    find_listed(registry, reference)?.map(|(_, dag)| dag).ok_or_else(missing)
}

pub fn job_artifact_ref(registry_root: &super::super::FilePath, job_ref: &str) -> super::super::Result<String> {
    artifact_ref_in(registry_root, job_ref)
}

pub fn job_artifact_ref_with_root(
    registry_root: &crate::objects::CapabilityArtifactRoot,
    job_ref: &str,
) -> super::super::Result<String> {
    artifact_ref_in(registry_root, job_ref)
}

pub fn read_job_dag(
    registry_root: &super::super::FilePath,
    reference: &str,
) -> super::super::Result<super::super::JobDag> {
    dag_in(registry_root, reference)
}

pub fn read_job_dag_with_root(
    registry_root: &crate::objects::CapabilityArtifactRoot,
    reference: &str,
) -> super::super::Result<super::super::JobDag> {
    dag_in(registry_root, reference)
}

pub fn read_job_dag_file_or_ref(
    registry_root: &super::super::FilePath,
    spec: &str,
) -> super::super::Result<super::super::JobDag> {
    let path = super::super::FilePath::new(spec);
    if !path.exists() {
        return read_job_dag(registry_root, spec);
    }
    let text = std::fs::read_to_string(path).map_err(super::super::Failure::from)?;
    let value = crate::codec::parse_text(&text)?;
    super::super::parse_job_dag_value(&value)
}

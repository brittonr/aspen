//! Finding installed job graphs in the artifact registry, by job ref or artifact ref, under a
//! registry path or a capability-rooted registry.

/// A registry the job artifacts are listed and read from.
trait ArtifactSource {
    fn job_artifacts(&self) -> super::Result<Vec<crate::artifacts::ArtifactRecord>>;

    fn payload(&self, artifact_ref: &str) -> super::Result<super::IoValue>;
}

impl ArtifactSource for super::FilePath {
    fn job_artifacts(&self) -> super::Result<Vec<crate::artifacts::ArtifactRecord>> {
        crate::artifacts::list_artifacts(self, Some(super::JOB_ARTIFACT_KIND))
    }

    fn payload(&self, artifact_ref: &str) -> super::Result<super::IoValue> {
        crate::artifacts::read_payload(self, artifact_ref)
    }
}

impl ArtifactSource for crate::artifacts::CapabilityArtifactRoot {
    fn job_artifacts(&self) -> super::Result<Vec<crate::artifacts::ArtifactRecord>> {
        crate::artifacts::list_artifacts_with_root(self, Some(super::JOB_ARTIFACT_KIND))
    }

    fn payload(&self, artifact_ref: &str) -> super::Result<super::IoValue> {
        crate::artifacts::read_payload_with_root(self, artifact_ref)
    }
}

/// The first listed job artifact whose graph or artifact ref is `reference`, with its graph.
fn find_listed(
    registry: &(impl ArtifactSource + ?Sized),
    reference: &str,
) -> super::Result<Option<(String, super::JobDag)>> {
    for artifact in registry.job_artifacts()? {
        let payload = registry.payload(&artifact.artifact_ref)?;
        let dag = super::parse_job_dag_value(&payload)?;
        if dag.job_ref == reference || artifact.artifact_ref == reference {
            return Ok(Some((artifact.artifact_ref, dag)));
        }
    }
    Ok(None)
}

fn artifact_ref_in(registry: &(impl ArtifactSource + ?Sized), job_ref: &str) -> super::Result<String> {
    super::fields::validate_ref(job_ref, "job artifact lookup ref")?;
    find_listed(registry, job_ref)?
        .map(|(artifact_ref, _)| artifact_ref)
        .ok_or_else(|| super::MoltenError::invalid_harness(format!("job artifact {job_ref} not found in registry")))
}

/// The graph stored directly under `reference`, if it reads and parses.
fn direct_dag(registry: &(impl ArtifactSource + ?Sized), reference: &str) -> Option<super::JobDag> {
    let payload = registry.payload(reference).ok()?;
    super::parse_job_dag_value(&payload).ok()
}

fn dag_in(registry: &(impl ArtifactSource + ?Sized), reference: &str) -> super::Result<super::JobDag> {
    let missing = || super::MoltenError::invalid_harness(format!("job dag {reference} not found in registry"));
    if super::fields::validate_ref(reference, "job ref").is_err() {
        return Err(missing());
    }
    if let Some(dag) = direct_dag(registry, reference) {
        return Ok(dag);
    }
    find_listed(registry, reference)?.map(|(_, dag)| dag).ok_or_else(missing)
}

pub fn job_artifact_ref(registry_root: &super::FilePath, job_ref: &str) -> super::Result<String> {
    artifact_ref_in(registry_root, job_ref)
}

pub fn job_artifact_ref_with_root(
    registry_root: &crate::artifacts::CapabilityArtifactRoot,
    job_ref: &str,
) -> super::Result<String> {
    artifact_ref_in(registry_root, job_ref)
}

pub fn read_job_dag(registry_root: &super::FilePath, reference: &str) -> super::Result<super::JobDag> {
    dag_in(registry_root, reference)
}

pub fn read_job_dag_with_root(
    registry_root: &crate::artifacts::CapabilityArtifactRoot,
    reference: &str,
) -> super::Result<super::JobDag> {
    dag_in(registry_root, reference)
}

pub fn read_job_dag_file_or_registry(registry_root: &super::FilePath, spec: &str) -> super::Result<super::JobDag> {
    let path = super::FilePath::new(spec);
    if !path.exists() {
        return read_job_dag(registry_root, spec);
    }
    let text = std::fs::read_to_string(path).map_err(super::MoltenError::from)?;
    let value = crate::preserves_rail::parse_text(&text)?;
    super::parse_job_dag_value(&value)
}

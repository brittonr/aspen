use super::super::*;

pub(in crate::remediator) fn read_run_artifacts(
    scope: &str,
    artifacts_dir: &Path,
    require_object_corpus: bool,
) -> Result<RunArtifacts> {
    let status = read_artifact_text(artifacts_dir.join(STATUS_NAME), STATUS_NAME)?;
    let summary = read_artifact_text(artifacts_dir.join(SUMMARY_NAME), SUMMARY_NAME)?;
    let object_path = artifacts_dir.join(OBJECT_CORPUS_RECEIPT_NAME);
    let object_corpus = if object_path.exists() {
        Some(read_artifact_text(object_path, OBJECT_CORPUS_RECEIPT_NAME)?)
    } else if require_object_corpus {
        return Err(Failure::invalid_harness(format!(
            "octet remediation requires {} under {}",
            OBJECT_CORPUS_RECEIPT_NAME,
            artifacts_dir.display()
        )));
    } else {
        None
    };
    debug_assert!(!scope.is_empty());
    debug_assert!(!require_object_corpus || object_corpus.is_some());
    Ok(RunArtifacts {
        scope: scope.to_string(),
        status,
        summary,
        object_corpus,
    })
}

pub(in crate::remediator) fn read_artifact_text(path: PathBuf, name: &str) -> Result<ArtifactText> {
    let bytes = fs::read(&path)?;
    let text = String::from_utf8(bytes.clone()).map_err(|error| {
        Failure::invalid_harness(format!("octet remediation artifact {name} is not UTF-8: {error}"))
    })?;
    Ok(ArtifactText {
        name: name.to_string(),
        content_ref: bytes_ref(&bytes),
        text,
    })
}

type CliError = molten::failures::Failure;
type FsPath = std::path::Path;
type FsPathBuf = std::path::PathBuf;
type IoValue = preserves::IOValue;

pub(crate) fn emit_analysis(value: &IoValue, out: Option<&FsPathBuf>) -> Result<(), CliError> {
    let text = molten::codec::to_text(value)?;
    write_optional_output(out, &text)
}

pub(crate) fn emit_job_analysis(value: &IoValue, out: Option<&FsPathBuf>) -> Result<(), CliError> {
    emit_analysis(value, out)
}

pub(crate) fn read_preserves_files(paths: &[FsPathBuf]) -> Result<Vec<IoValue>, CliError> {
    let mut values = super::core::Items::new(super::JOB_CLI_EVIDENCE_LIMIT, "Preserves input files");
    for path in paths {
        values.push(crate::app::shared::io::read_preserves_file(path)?)?;
    }
    Ok(values.into_vec())
}

pub(crate) fn values_canonical_refs(values: &[IoValue]) -> Result<Vec<String>, CliError> {
    let mut refs = super::core::Items::new(super::JOB_CLI_EVIDENCE_LIMIT, "Preserves input refs");
    for value in values {
        refs.push(molten::codec::canonical_hash(value)?)?;
    }
    Ok(refs.into_vec())
}

pub(crate) fn write_indexed_values(out: &FsPath, prefix: &str, values: &[IoValue]) -> Result<(), CliError> {
    for (index, value) in values.iter().enumerate() {
        crate::app::shared::io::write_file(
            &out.join(format!("{prefix}-{index:02}.preserves")),
            &molten::codec::to_text(value)?,
        )?;
    }
    Ok(())
}

pub(crate) fn write_optional_output(out: Option<&FsPathBuf>, contents: &str) -> Result<(), CliError> {
    if let Some(path) = out {
        crate::app::shared::io::write_file(path, contents)?;
    } else {
        println!("{contents}");
    }
    Ok(())
}

pub(crate) fn content_arg(value: &str, label: &str) -> Result<molten::workload::ArtifactContentRef, CliError> {
    let parts = value.split('@').collect::<Vec<_>>();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(CliError::invalid_harness(format!(
            "job {label} must be formatted as <content-ref>@<size>@<format>[@<schema-ref>]"
        )));
    }
    let size = parts[1]
        .parse::<u64>()
        .map_err(|error| CliError::invalid_harness(format!("job {label} size is invalid: {error}")))?;
    let schema_ref = if parts.len() == 4 {
        Some(parts[3].to_string())
    } else {
        None
    };
    Ok(molten::workload::ArtifactContentRef {
        content_ref: parts[0].to_string(),
        size,
        format: parts[2].to_string(),
        schema_ref,
    })
}

pub(crate) fn synthetic_ref(kind: &str, label: &str) -> Result<String, CliError> {
    molten::codec::canonical_hash(&molten::codec::record("job-cli-ref", vec![
        molten::codec::string(kind),
        molten::codec::string(label),
    ]))
}

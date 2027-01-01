//! Shared filesystem, Preserves, receipt, and failure I/O helpers for CLI subcommands.

/// Read raw bytes from `path`.
pub(crate) fn read_bytes(path: &std::path::Path) -> molten::failures::Result<Vec<u8>> {
    std::fs::read(path).map_err(molten::failures::Failure::from)
}

/// Write raw bytes to `path`, creating parent directories when present.
pub(crate) fn write_bytes(path: &std::path::Path, bytes: &[u8]) -> molten::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    std::fs::write(path, bytes).map_err(molten::failures::Failure::from)
}

/// Write UTF-8 text to `path`, creating parent directories when present.
pub(crate) fn write_file(path: &std::path::Path, contents: &str) -> molten::failures::Result<()> {
    write_bytes(path, contents.as_bytes())
}

/// Read and parse a Preserves text file into an `IOValue`.
pub(crate) fn read_preserves_file(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&text)
}

/// Render a kernel `PackedValue` as Preserves text.
pub(crate) fn packed_text(value: &molten_preserves_core::model::PackedValue) -> molten::failures::Result<String> {
    molten::codec::to_text(&molten::codec::iovalue_from_packed(value)?)
}

/// Compute the canonical content ref of a Preserves text file.
pub(crate) fn preserves_file_ref(path: &std::path::Path) -> molten::failures::Result<String> {
    let value = read_preserves_file(path)?;
    molten::codec::canonical_hash(&value)
}

/// Compute canonical content refs for each Preserves text file in `paths`.
pub(crate) fn preserves_file_refs(paths: &[std::path::PathBuf]) -> molten::failures::Result<Vec<String>> {
    let mut refs = Vec::with_capacity(paths.len());
    for path in paths {
        refs.push(preserves_file_ref(path)?);
    }
    Ok(refs)
}

/// Compute the raw content ref of a file's bytes.
pub(crate) fn raw_file_ref(path: &std::path::Path) -> molten::failures::Result<String> {
    let bytes = read_bytes(path)?;
    Ok(molten::codec::content_ref_from_bytes(&bytes))
}

/// Compute raw content refs for each file in `paths`.
pub(crate) fn raw_file_refs(paths: &[std::path::PathBuf]) -> molten::failures::Result<Vec<String>> {
    let mut refs = Vec::with_capacity(paths.len());
    for path in paths {
        refs.push(raw_file_ref(path)?);
    }
    Ok(refs)
}

/// Emit a Preserves receipt either to `path` (announcing on stdout) or to stdout (logging ref on
/// stderr).
pub(crate) fn emit_named_receipt(
    path: Option<&std::path::PathBuf>,
    label: &str,
    receipt: &preserves::IOValue,
) -> molten::failures::Result<()> {
    let receipt_text = molten::codec::to_text(receipt)?;
    let receipt_ref = molten::codec::canonical_hash(receipt)?;
    if let Some(path) = path {
        write_file(path, &receipt_text)?;
        println!("{label} {receipt_ref} written to {}", path.display());
    } else {
        println!("{receipt_text}");
        eprintln!("{label} {receipt_ref}");
    }
    Ok(())
}

/// Write a Preserves value to `out` if provided, or print it to stdout; returns whether a file was
/// written.
pub(crate) fn write_optional_preserves(
    out: Option<&std::path::PathBuf>,
    value: &preserves::IOValue,
) -> molten::failures::Result<bool> {
    let text = molten::codec::to_text(value)?;
    if let Some(path) = out {
        write_file(path, &text)?;
        Ok(true)
    } else {
        println!("{text}");
        Ok(false)
    }
}

/// Print a summary to stdout when output went to a file, or to stderr when stdout already holds the
/// artifact.
pub(crate) fn print_or_log_summary(is_written_to_file: bool, summary: &str) {
    if is_written_to_file {
        println!("{summary}");
    } else {
        eprintln!("{summary}");
    }
}

/// Write indexed `<prefix>-<index>.preserves` files for a slice of `IOValue`s.
pub(crate) fn write_indexed_values(
    out: &std::path::Path,
    prefix: &str,
    values: &[preserves::IOValue],
) -> molten::failures::Result<()> {
    for (index, value) in values.iter().enumerate() {
        write_file(&out.join(format!("{prefix}-{index}.preserves")), &molten::codec::to_text(value)?)?;
    }
    Ok(())
}

/// Write indexed `<prefix>-<index>.preserves` files for a slice of `PackedValue`s.
pub(crate) fn write_indexed_packed_values(
    out: &std::path::Path,
    prefix: &str,
    values: &[molten_preserves_core::model::PackedValue],
) -> molten::failures::Result<()> {
    for (index, value) in values.iter().enumerate() {
        write_file(&out.join(format!("{prefix}-{index}.preserves")), &packed_text(value)?)?;
    }
    Ok(())
}

/// Emit a Preserves failure record either to `path` or stdout, always reporting the failure ref on
/// stderr.
pub(crate) fn emit_failure(
    path: Option<&std::path::PathBuf>,
    failure: &preserves::IOValue,
) -> molten::failures::Result<()> {
    let failure_text = molten::codec::to_text(failure)?;
    let failure_ref = molten::codec::canonical_hash(failure)?;
    if let Some(path) = path {
        write_file(path, &failure_text)?;
        eprintln!("failure {failure_ref} written to {}", path.display());
    } else {
        println!("{failure_text}");
        eprintln!("failure {failure_ref}");
    }
    Ok(())
}

/// Construct and emit a structured testbed failure record for `phase` and `error`.
pub(crate) fn write_optional_failure(
    path: Option<&std::path::PathBuf>,
    phase: &'static str,
    error: &molten::failures::Failure,
    diagnostics: Option<Vec<preserves::IOValue>>,
) -> molten::failures::Result<()> {
    let failure = molten::testbed::failure_value(phase, error, diagnostics.unwrap_or_default());
    emit_failure(path, &failure)
}

/// Construct and emit a failure record enriched with an artifact ref and value.
pub(crate) fn write_optional_artifact_failure(
    path: Option<&std::path::PathBuf>,
    phase: &'static str,
    error: &molten::failures::Failure,
    artifact_value: &preserves::IOValue,
) -> molten::failures::Result<()> {
    let artifact_ref = molten::codec::canonical_hash(artifact_value)?;
    write_optional_failure(
        path,
        phase,
        error,
        Some(vec![
            molten::codec::record("artifact-ref", vec![molten::codec::string(&artifact_ref)]),
            molten::codec::record("artifact", vec![artifact_value.clone()]),
        ]),
    )
}

/// Construct and emit a failure record enriched with a report value.
pub(crate) fn write_optional_report_failure(
    path: Option<&std::path::PathBuf>,
    phase: &'static str,
    error: &molten::failures::Failure,
    report_value: &preserves::IOValue,
) -> molten::failures::Result<()> {
    let failure = molten::testbed::report_failure_value(phase, error, report_value)?;
    emit_failure(path, &failure)
}

/// Read and parse a Preserves file, emitting a structured failure record on read or parse errors.
pub(crate) fn read_preserves_file_with_failure(
    path: &std::path::Path,
    failure_out: Option<&std::path::PathBuf>,
    phase: &'static str,
) -> molten::failures::Result<preserves::IOValue> {
    let text = match std::fs::read_to_string(path).map_err(molten::failures::Failure::from) {
        Ok(text) => text,
        Err(error) => {
            write_optional_failure(failure_out, phase, &error, None)?;
            return Err(error);
        }
    };
    match molten::codec::parse_text(&text) {
        Ok(value) => Ok(value),
        Err(error) => {
            write_optional_failure(failure_out, phase, &error, None)?;
            Err(error)
        }
    }
}

pub(crate) fn synthetic_remote_ref(label: &str) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("remote-cli-ref", vec![molten::codec::string(label)]))
}

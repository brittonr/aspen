type FilePath = std::path::PathBuf;
type Outcome<T> = molten::error::Result<T>;
type PackedValue = molten_preserves_core::model::PackedValue;

/// Coordination artifacts are packed values; the CLI reads and writes their Preserves text form.
pub(super) fn read_preserves_file(path: &std::path::Path) -> Outcome<PackedValue> {
    let text = std::fs::read_to_string(path).map_err(molten::error::Failure::from)?;
    molten::preserves_rail::packed_from_iovalue(&molten::preserves_rail::parse_text(&text)?)
}

pub(super) fn to_text(value: &PackedValue) -> Outcome<String> {
    molten::preserves_rail::to_text(&molten::preserves_rail::iovalue_from_packed(value)?)
}

pub(super) fn write_indexed_values(out: &std::path::Path, prefix: &str, values: &[PackedValue]) -> Outcome<()> {
    for (index, value) in values.iter().enumerate() {
        write_file(&out.join(format!("{prefix}-{index}.preserves")), &to_text(value)?)?;
    }
    Ok(())
}

pub(super) fn write_optional_preserves(out: Option<&FilePath>, value: &PackedValue) -> Outcome<bool> {
    if let Some(path) = out {
        write_file(path, &to_text(value)?)?;
        Ok(true)
    } else {
        println!("{}", to_text(value)?);
        Ok(false)
    }
}

pub(super) fn print_or_log_summary(is_written_to_file: bool, summary: &str) {
    if is_written_to_file {
        println!("{summary}");
    } else {
        eprintln!("{summary}");
    }
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> Outcome<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::error::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::error::Failure::from)
}

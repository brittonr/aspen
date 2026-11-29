pub(super) fn write_indexed_values(
    out: &std::path::Path,
    prefix: &str,
    values: &[molten_preserves_core::model::PackedValue],
) -> molten::error::Result<()> {
    for (index, value) in values.iter().enumerate() {
        write_file(&out.join(format!("{prefix}-{index}.preserves")), &packed_text(value)?)?;
    }
    Ok(())
}

/// The Preserves text of a kernel value.
pub(super) fn packed_text(value: &molten_preserves_core::model::PackedValue) -> molten::error::Result<String> {
    molten::preserves_rail::to_text(&molten::preserves_rail::iovalue_from_packed(value)?)
}

pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::error::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::error::Failure::from)?;
    molten::preserves_rail::parse_text(&text)
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::error::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::error::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::error::Failure::from)
}

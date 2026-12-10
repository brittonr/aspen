pub(super) fn write_indexed_values(
    out: &std::path::Path,
    prefix: &str,
    values: &[preserves::IOValue],
) -> molten::failures::Result<()> {
    for (index, value) in values.iter().enumerate() {
        write_file(&out.join(format!("{prefix}-{index}.preserves")), &molten::codec::to_text(value)?)?;
    }
    Ok(())
}

pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&text)
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::failures::Failure::from)
}

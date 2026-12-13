/// Writes a retention artifact to `out`, or prints it; the value may be the kernel's packed value
/// or an `IOValue`.
pub(crate) fn write_optional_preserves(
    out: Option<&std::path::PathBuf>,
    value: &dyn molten::custody::ArtifactValue,
) -> molten::failures::Result<bool> {
    let text = molten::codec::to_text(&value.io_value()?)?;
    if let Some(path) = out {
        crate::cli::shared::io::write_file(path, &text)?;
        Ok(true)
    } else {
        println!("{text}");
        Ok(false)
    }
}

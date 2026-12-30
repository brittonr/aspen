type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;
type PackedValue = molten_preserves_core::model::PackedValue;

/// Coordination artifacts are packed values; the CLI reads and writes their Preserves text form.
pub(super) fn read_preserves_file(path: &std::path::Path) -> Outcome<PackedValue> {
    molten::codec::packed_from_iovalue(&crate::app::shared::io::read_preserves_file(path)?)
}

pub(super) fn write_optional_preserves(out: Option<&FilePath>, value: &PackedValue) -> Outcome<bool> {
    let text = crate::app::shared::io::packed_text(value)?;
    if let Some(path) = out {
        crate::app::shared::io::write_file(path, &text)?;
        Ok(true)
    } else {
        println!("{text}");
        Ok(false)
    }
}

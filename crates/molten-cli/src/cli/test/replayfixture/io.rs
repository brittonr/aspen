pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    crate::cli::shared::io::read_preserves_file(path)
}

pub(super) fn write_optional_preserves(
    out: Option<&std::path::PathBuf>,
    value: &preserves::IOValue,
) -> molten::failures::Result<bool> {
    crate::cli::shared::io::write_optional_preserves(out, value)
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::failures::Result<()> {
    crate::cli::shared::io::write_file(path, contents)
}

pub(super) fn print_or_log_summary(is_written_to_file: bool, summary: &str) {
    crate::cli::shared::io::print_or_log_summary(is_written_to_file, summary);
}

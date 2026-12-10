pub(super) fn preserves_file_refs(paths: &[std::path::PathBuf]) -> molten::failures::Result<Vec<String>> {
    let mut refs = Vec::with_capacity(paths.len());
    for path in paths {
        refs.push(preserves_file_ref(path)?);
    }
    Ok(refs)
}

pub(super) fn preserves_file_ref(path: &std::path::Path) -> molten::failures::Result<String> {
    let value = read_preserves_file(path)?;
    molten::codec::canonical_hash(&value)
}

pub(super) fn raw_file_refs(paths: &[std::path::PathBuf]) -> molten::failures::Result<Vec<String>> {
    let mut refs = Vec::with_capacity(paths.len());
    for path in paths {
        refs.push(raw_file_ref(path)?);
    }
    Ok(refs)
}

fn raw_file_ref(path: &std::path::Path) -> molten::failures::Result<String> {
    let bytes = std::fs::read(path).map_err(molten::failures::Failure::from)?;
    Ok(molten::codec::content_ref_from_bytes(&bytes))
}

pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&text)
}

pub(super) fn write_optional_preserves(
    path: Option<&std::path::PathBuf>,
    value: &preserves::IOValue,
) -> molten::failures::Result<bool> {
    let text = molten::codec::to_text(value)?;
    if let Some(path) = path {
        write_file(path, &text)?;
        Ok(true)
    } else {
        println!("{text}");
        Ok(false)
    }
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::failures::Failure::from)
}

pub(super) fn print_or_log_summary(is_written_to_file: bool, summary: &str) {
    if is_written_to_file {
        println!("{summary}");
    } else {
        eprintln!("{summary}");
    }
}

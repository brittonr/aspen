pub(super) fn local_ref(kind: &str, label: &str) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("eval-cache-cli-ref", vec![
        molten::codec::string(kind),
        molten::codec::string(label),
    ]))
}

pub(super) fn preserves_sequence_strings(values: &[String]) -> preserves::IOValue {
    molten::codec::sequence(values.iter().map(molten::codec::string).collect())
}

pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&text)
}

pub(super) fn emit_named_receipt(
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

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::failures::Failure::from)
}

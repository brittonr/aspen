type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn print_catalog_items(items: &[preserves::IOValue]) -> Outcome<()> {
    for item in items {
        println!("{}", molten::codec::to_text(item)?);
    }
    Ok(())
}

pub(super) fn read_preserves_file(path: &std::path::Path) -> Outcome<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&text)
}

pub(super) fn emit_named_receipt(path: Option<&FilePath>, label: &str, receipt: &preserves::IOValue) -> Outcome<()> {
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

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> Outcome<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    }
    std::fs::write(path, contents).map_err(molten::failures::Failure::from)
}

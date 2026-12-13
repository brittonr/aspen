type Outcome<T> = molten::failures::Result<T>;

pub(super) fn print_catalog_items(items: &[preserves::IOValue]) -> Outcome<()> {
    for item in items {
        println!("{}", molten::codec::to_text(item)?);
    }
    Ok(())
}

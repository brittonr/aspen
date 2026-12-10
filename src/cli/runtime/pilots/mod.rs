#[cfg(feature = "spacewasm-pilot")]
#[path = "spacewasm.rs"]
pub(crate) mod spacewasm;

type Outcome<T> = molten::failures::Result<T>;

fn directory(path: &std::path::Path) -> Outcome<cap_std::fs::Dir> {
    cap_std::fs::Dir::open_ambient_dir(path, cap_std::ambient_authority()).map_err(molten::failures::Failure::from)
}

fn failure(error: String) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(error)
}

fn emit(value: &preserves::IOValue) -> Outcome<()> {
    println!("{}", molten::codec::to_text(value)?);
    Ok(())
}

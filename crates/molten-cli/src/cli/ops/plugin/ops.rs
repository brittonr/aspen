pub(super) struct InstallInput {
    pub(super) manifest: std::path::PathBuf,
    pub(super) registry: std::path::PathBuf,
    pub(super) out: std::path::PathBuf,
}

pub(super) struct FixtureInput {
    pub(super) state_root: std::path::PathBuf,
    pub(super) out: std::path::PathBuf,
}

pub(super) fn install(input: InstallInput) -> molten::failures::Result<()> {
    let InstallInput {
        manifest,
        registry,
        out,
    } = input;
    let manifest_value = crate::app::shared::io::read_preserves_file(&manifest)?;
    let receipt = molten::extension::install_plugin(&registry, &manifest_value)?;
    let receipt_value = molten::codec::iovalue_from_packed(&receipt.value)?;
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&receipt_value)?)?;
    println!(
        "plugin install decision={} receipt={} manifest={} out={}",
        receipt.decision,
        receipt.receipt_ref,
        receipt.manifest_ref,
        out.display()
    );
    Ok(())
}

pub(super) fn run_fixture(input: FixtureInput) -> molten::failures::Result<()> {
    let FixtureInput { state_root, out } = input;
    let run = molten::extension::minimal_plugin_fixture(&state_root)?;
    std::fs::create_dir_all(&out).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_file(&out.join("report.preserves"), &molten::codec::to_text(&run.report_value)?)?;
    crate::app::shared::io::write_indexed_values(&out, "evidence", &run.evidence_values)?;
    println!(
        "plugin fixture decision={} manifest={} install={} health={} removal={} out={}",
        run.decision,
        run.manifest_ref,
        run.install_receipt_ref,
        run.health_receipt_ref,
        run.removal_receipt_ref,
        out.display()
    );
    Ok(())
}

pub(super) fn show(artifact: std::path::PathBuf) -> molten::failures::Result<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    println!("{}", molten::extension::plugin_summary(&value)?);
    Ok(())
}

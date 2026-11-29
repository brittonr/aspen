pub(super) fn run_fixture(out: std::path::PathBuf) -> molten::error::Result<()> {
    let scratch = tempfile::Builder::new().prefix("molten-secrets-retention-").tempdir()?;
    let run = molten::secrets::run_secrets_fixture(scratch.path())?;
    std::fs::create_dir_all(&out).map_err(molten::error::Failure::from)?;
    let records = [
        ("report", &run.value),
        ("secret", &run.secret.value),
        ("encrypted-ref", &run.encrypted.value),
        ("redaction-marker", &run.marker.value),
        ("redaction-transform", &run.transform.value),
        ("reveal-denied", &run.reveal_denied.value),
        ("reveal-pass", &run.reveal_pass.value),
        ("decrypt-denied", &run.decrypt_denied.value),
        ("decrypt-pass", &run.decrypt_pass.value),
        ("commitment-replay", &run.replay.value),
        ("cleanup", &run.cleanup.value),
        ("private-bundle-profile", &run.private_bundle.value),
    ];
    for (name, value) in records {
        super::io::write_file(&out.join(format!("{name}.preserves")), &super::io::packed_text(value)?)?;
    }
    super::io::write_indexed_values(&out, "evidence", &run.evidence_values)?;
    let report = molten::preserves_rail::iovalue_from_packed(&run.value)?;
    super::io::write_file(&out.join("summary.txt"), &molten::secrets::fixture_report_summary(&report)?)?;
    println!("secrets fixture ok report={} out={}", run.report_ref, out.display());
    Ok(())
}

pub(super) fn show(artifact: std::path::PathBuf) -> molten::error::Result<()> {
    let value = super::io::read_preserves_file(&artifact)?;
    match molten::secrets::fixture_report_summary(&value) {
        Ok(summary) => println!("{summary}"),
        Err(_) => println!("{}", molten::secrets::secrets_summary(&value)?),
    }
    Ok(())
}

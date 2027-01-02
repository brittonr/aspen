pub(super) fn run_fixture(out: std::path::PathBuf) -> molten::failures::Result<()> {
    let scratch = tempfile::Builder::new().prefix("molten-secrets-retention-").tempdir()?;
    let run = molten::vault::run_secrets_fixture(scratch.path())?;
    std::fs::create_dir_all(&out).map_err(molten::failures::Failure::from)?;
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
        crate::app::shared::io::write_file(
            &out.join(format!("{name}.preserves")),
            &crate::app::shared::io::packed_text(value)?,
        )?;
    }
    crate::app::shared::io::write_indexed_packed_values(&out, "evidence", &run.evidence_values)?;
    let report = molten::codec::iovalue_from_packed(&run.value)?;
    debug_assert!(!run.report_ref.is_empty(), "secrets fixture report ref must be non-empty");
    debug_assert!(out.join("report.preserves").exists(), "secrets fixture report.preserves must exist");
    crate::app::shared::io::write_file(&out.join("summary.txt"), &molten::vault::fixture_report_summary(&report)?)?;
    println!("secrets fixture ok report={} out={}", run.report_ref, out.display());
    Ok(())
}

pub(super) fn show(artifact: std::path::PathBuf) -> molten::failures::Result<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    match molten::vault::fixture_report_summary(&value) {
        Ok(summary) => println!("{summary}"),
        Err(_) => println!("{}", molten::vault::secrets_summary(&value)?),
    }
    Ok(())
}

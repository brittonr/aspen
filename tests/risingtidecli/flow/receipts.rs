fn seed_vm_and_decode(
    state_root: &std::path::Path,
    ctx: super::super::CandidateContext<'_>,
) -> super::super::TestResult<(String, std::path::PathBuf)> {
    let super::super::CandidateContext {
        state_str,
        candidate_gen,
    } = ctx;
    let vm_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "britton-desktop",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "deterministic_chaos_control_vm",
            "--status",
            "verified",
            "--non-claim",
            "does not claim Apple Silicon Darwin boot",
            "--profile",
            "chaos-vm-tier1",
            "--ttl-secs",
            "3600",
            "--logical-tick",
            "100",
            "--recorded-at-unix",
            "2000",
            "--json",
        ],
        "emit vm",
    )?;
    let vm_blake3 = vm_json["receipt_blake3"].as_str().ok_or("receipt_blake3 string")?;
    let signer_pubkey = vm_json["receipt"]["signer_key_id"].as_str().ok_or("signer_key_id string")?.to_owned();
    assert_eq!(vm_blake3.len(), 64);
    assert_eq!(vm_json["envelope_encoding"], serde_json::json!("kamacite-preserves-packed-canonical-v2"));
    assert_eq!(vm_json["envelope_digest_blake3"].as_str().ok_or("envelope digest")?.len(), 64);
    let vm_receipt_file = state_root.join("rising-tide").join("receipts").join(format!("{vm_blake3}.preserves"));
    assert!(vm_receipt_file.exists(), "canonical Preserves v2 receipt envelope written atomically");
    let (_, decoded_env) = molten::rising_tide::decode_rising_tide_receipt_envelope(&std::fs::read(&vm_receipt_file)?)?;
    assert_eq!(
        decoded_env.envelope_digest().as_hex(),
        vm_json["envelope_digest_blake3"].as_str().ok_or("envelope digest")?
    );
    Ok((signer_pubkey, vm_receipt_file))
}

fn seed_non_qualifying(ctx: super::super::CandidateContext<'_>) -> super::super::TestResult {
    let super::super::CandidateContext {
        state_str,
        candidate_gen,
    } = ctx;
    let _ = super::super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "loopback_unit",
            "--status",
            "verified",
            "--non-claim",
            "unit test only; does not claim physical hardware boot",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "2001",
            "--json",
        ],
        "emit unit",
    )?;
    let _ = super::super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "britton-mac-pro",
            "--arch",
            "aarch64-darwin",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "not_applicable",
            "--non-claim",
            "macOS host cannot run Linux physical boot qualification",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "2002",
            "--json",
        ],
        "emit na",
    )?;
    debug_assert!(!state_str.is_empty());
    debug_assert!(!candidate_gen.is_empty());
    Ok(())
}

pub(super) fn seed_initial(
    state_root: &std::path::Path,
    ctx: super::super::CandidateContext<'_>,
) -> super::super::TestResult<(String, std::path::PathBuf)> {
    let result = seed_vm_and_decode(state_root, ctx)?;
    seed_non_qualifying(ctx)?;
    Ok(result)
}

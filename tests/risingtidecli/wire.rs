fn emit_base_v2_receipt(
    state_root: &std::path::Path,
    ctx: super::CandidateContext<'_>,
) -> super::TestResult<(String, std::path::PathBuf, Vec<u8>)> {
    let super::CandidateContext {
        state_str,
        candidate_gen,
    } = ctx;
    let emit_json = super::run_molten_json(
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
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "v2 envelope fail-closed check",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "1000",
            "--json",
        ],
        "emit base v2 receipt",
    )?;
    let receipt_blake3 = emit_json["receipt_blake3"].as_str().ok_or("receipt_blake3")?;
    let signer_pubkey = emit_json["receipt"]["signer_key_id"].as_str().ok_or("signer_key_id")?.to_owned();
    let receipt_path = state_root.join("rising-tide").join("receipts").join(format!("{receipt_blake3}.preserves"));
    let original_bytes = std::fs::read(&receipt_path)?;
    debug_assert!(!signer_pubkey.is_empty());
    debug_assert!(!original_bytes.is_empty());
    Ok((signer_pubkey, receipt_path, original_bytes))
}

struct EnvelopeCheck<'a> {
    state_root: &'a std::path::Path,
    state_str: &'a str,
    signer_pubkey: &'a str,
    receipt_path: &'a std::path::Path,
}

fn verify_corrupt_and_legacy_envelopes(check: EnvelopeCheck<'_>) -> super::TestResult {
    let EnvelopeCheck {
        state_root,
        state_str,
        signer_pubkey,
        receipt_path,
    } = check;
    let original_bytes = std::fs::read(receipt_path)?;
    let mut bit_flipped = original_bytes.clone();
    let idx = bit_flipped.len() / 2;
    bit_flipped[idx] ^= 0xff;
    std::fs::write(receipt_path, &bit_flipped)?;
    let matrix_args = [
        "rising-tide",
        "matrix",
        "--state-root",
        state_str,
        "--trusted-pubkey",
        signer_pubkey,
        "--now-unix",
        "1100",
        "--json",
    ];
    super::assert_molten_denied(&matrix_args, "corrupted v2 envelope must fail closed")?;

    std::fs::write(receipt_path, br#"{"schema":"aspen.rising-tide.receipt.v1"}"#)?;
    super::assert_molten_denied(&matrix_args, "raw JSON inside .preserves must fail closed")?;

    std::fs::write(receipt_path, &original_bytes)?;
    std::fs::write(
        state_root.join("rising-tide").join("receipts").join("legacy.json"),
        br#"{"schema":"aspen.rising-tide.receipt.v1"}"#,
    )?;
    super::assert_molten_denied(&matrix_args, "legacy .json receipt in receipts/ must fail closed")?;
    debug_assert_ne!(bit_flipped, original_bytes);
    debug_assert!(receipt_path.is_file());
    Ok(())
}

// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]
#[test]
fn cli_rising_tide_fails_closed_on_trailing_bytes_corrupt_v2_envelope_and_legacy_json() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let state_root = tmp.path().join("v2-fail-closed");
    let state_str = super::utf8_str(&state_root)?;
    let candidate_gen = super::gen_hex("gen-v2-fail-closed");

    let (signer_pubkey, receipt_path, original_bytes) = emit_base_v2_receipt(&state_root, super::CandidateContext {
        state_str,
        candidate_gen: &candidate_gen,
    })?;

    let mut with_trailing = original_bytes.clone();
    with_trailing.push(0x00);
    std::fs::write(&receipt_path, &with_trailing)?;
    super::assert_molten_denied(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            &candidate_gen,
            "--require",
            "fresh_physical_host",
            "--trusted-pubkey",
            &signer_pubkey,
            "--now-unix",
            "1100",
            "--json",
        ],
        "trailing bytes in v2 envelope must fail closed",
    )?;

    std::fs::write(&receipt_path, &original_bytes)?;
    verify_corrupt_and_legacy_envelopes(EnvelopeCheck {
        state_root: &state_root,
        state_str,
        signer_pubkey: &signer_pubkey,
        receipt_path: &receipt_path,
    })
}

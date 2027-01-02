//! `molten node seal-mantle-trust` & `molten node verify-mantle-trust`: seal and verify
//! `kamacite-preserves-packed-canonical-v2` `source-gate-trust` `vein_envelope` records pinned
//! strictly to [`PinnedTrustRoot`], with strictly read-only non-admitting `--legacy-audit`.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

#[cfg(test)]
#[path = "mantle/fixture.rs"]
mod fixture;
#[path = "mantle/io.rs"]
mod io;
#[cfg(test)]
#[path = "mantle/tests.rs"]
mod tests;

pub(crate) fn seal_mantle_trust(input: super::super::command::base::SealMantleTrust) -> molten::failures::Result<()> {
    let super::super::command::base::SealMantleTrust {
        host,
        molten_bin,
        fleet_tcb_ca_dir,
        signing_key_file,
        generate_key,
        out,
    } = input;

    let molten_bin_path = match molten_bin {
        Some(path) => path,
        None => std::fs::canonicalize("/proc/self/exe").map_err(molten::failures::Failure::from)?,
    };

    let signing_key = io::load_or_generate_signing_key(&signing_key_file, generate_key)?;
    let validated =
        molten::daemon_core::seal_mantle_trust_paths(&host, &molten_bin_path, &fleet_tcb_ca_dir, &signing_key)?;
    let molten_bin_blake3 = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(
        &validated.molten_bin_blake3,
    )
    .map_err(|error| molten::failures::Failure::invalid_harness(format!("non-canonical molten_bin_blake3: {error}")))?;
    let fleet_tcb_pins_blake3 =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(&validated.fleet_tcb_pins_blake3).map_err(
            |error| molten::failures::Failure::invalid_harness(format!("non-canonical fleet_tcb_pins_blake3: {error}")),
        )?;

    let envelope = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
        molten::delegation::noble_admit::SourceGateTrustSignInput {
            host: &validated.host,
            molten_bin_path: &validated.molten_bin_path,
            molten_bin_blake3,
            fleet_tcb_ca_dir: &validated.fleet_tcb_ca_dir,
            fleet_tcb_pins_blake3,
        },
        &signing_key,
    )
    .map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("seal source-gate-trust v2 envelope: {error}"))
    })?;

    let v2_out_path = io::persist_sealed_outputs(&out, &validated, envelope.canonical_bytes())?;
    println!("{}", format_public_summary(&validated, &envelope, &out, &v2_out_path));
    debug_assert!(!envelope.canonical_bytes().is_empty());
    debug_assert!(v2_out_path.exists());
    Ok(())
}

pub(crate) fn verify_mantle_trust(
    input: super::super::command::base::VerifyMantleTrust,
) -> molten::failures::Result<()> {
    let bytes = io::read_bounded_trust_file(&input.trust)?;
    if input.legacy_audit {
        let diag = audit_legacy_mantle_trust_readonly(&bytes);
        println!("{}", format_legacy_audit_summary(&diag, &input.trust));
        return Err(molten::failures::Failure::invalid_harness(
            "source-gate-trust --legacy-audit is strictly read-only and never admits trust",
        ));
    }
    Err(molten::failures::Failure::invalid_harness(
        "source-gate-trust verification requires a compiled or attested PinnedTrustRoot; pass --legacy-audit for \
         read-only non-admitting JSON inspection",
    ))
}

/// Verification mode for `verify_mantle_trust_file_with_roots`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MantleTrustVerifyMode {
    /// Strict Ed25519 verification against the pinned trust root set.
    StrictVerify,
    /// Strictly read-only non-admitting diagnostic inspection of legacy JSON bytes.
    LegacyAuditReadonly,
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against an externally supplied [`PinnedTrustRootSet`] using Ed25519 `verify_strict`.
pub fn verify_mantle_trust_file_with_roots(
    path: &std::path::Path,
    pinned_roots: &molten::delegation::noble_admit::PinnedTrustRootSet,
    mode: MantleTrustVerifyMode,
) -> molten::failures::Result<molten::delegation::noble_admit::AdmittedSourceGateTrust> {
    let bytes = io::read_bounded_trust_file(path)?;
    match mode {
        MantleTrustVerifyMode::LegacyAuditReadonly => {
            let diag = audit_legacy_mantle_trust_readonly(&bytes);
            Err(molten::failures::Failure::invalid_harness(format!(
                "source-gate-trust --legacy-audit is strictly read-only (is_admitted={} raw_bytes_blake3={})",
                diag.is_admitted,
                diag.raw_bytes_blake3.as_hex()
            )))
        }
        MantleTrustVerifyMode::StrictVerify => {
            molten::delegation::noble_admit::verify_source_gate_trust_ed25519_with_set(&bytes, pinned_roots).map_err(
                |error| molten::failures::Failure::invalid_harness(format!("source-gate-trust v2 denied: {error}")),
            )
        }
    }
}

/// Strictly read-only, non-admitting diagnostic inspection of legacy JSON bytes.
pub(crate) fn audit_legacy_mantle_trust_readonly(
    raw_bytes: &[u8],
) -> molten::delegation::noble_admit::LegacyAuditDiagnostic {
    molten::delegation::noble_admit::audit_legacy_source_gate_trust_json_only(raw_bytes)
}

fn format_legacy_audit_summary(
    diag: &molten::delegation::noble_admit::LegacyAuditDiagnostic,
    path: &std::path::Path,
) -> String {
    format!(
        "node verify-mantle-trust mode=legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={} path={}",
        diag.is_admitted,
        diag.is_utf8_json_object,
        diag.byte_len,
        diag.raw_bytes_blake3.as_hex(),
        path.display()
    )
}

fn format_public_summary(
    trust: &molten::daemon_core::MantleTrust,
    envelope: &molten_preserves_core::kamacite_v2::VeinEnvelope,
    out: &std::path::Path,
    v2_out: &std::path::Path,
) -> String {
    format!(
        "node seal-mantle-trust format={} schema={} host={} molten_bin_blake3={} fleet_tcb_pins_blake3={} \
         ed25519_public_key={} envelope_digest={} out={} v2_out={}",
        molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
        envelope.schema_id(),
        trust.host,
        trust.molten_bin_blake3,
        trust.fleet_tcb_pins_blake3,
        trust.ed25519_public_key,
        envelope.envelope_digest().as_hex(),
        out.display(),
        v2_out.display()
    )
}

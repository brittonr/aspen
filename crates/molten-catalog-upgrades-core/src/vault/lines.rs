//! One-line, plaintext-free summaries of secret artifacts and of the confidentiality fixture
//! report.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::*;

const FIXTURE_REPORT_LABEL: &str = "secrets-fixture-report-v1";
const FIXTURE_REPORT_SCHEMA: &str = "molten.secrets.fixture-report.v1";

/// The refs of the records the confidentiality fixture produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureReportInput<'a> {
    pub secret_ref: &'a str,
    pub encrypted_ref: &'a str,
    pub marker_ref: &'a str,
    pub reveal_ref: &'a str,
    pub decrypt_ref: &'a str,
    pub replay_ref: &'a str,
    pub cleanup_ref: &'a str,
    pub private_bundle_ref: &'a str,
}

/// The summary of the secret artifact `value`, whose ledger artifact kind is `kind`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn secrets_summary(kind: &str, value: &PackedValue) -> Result<String> {
    if let Some(line) = summary_base(kind, value)? {
        return Ok(line);
    }
    if let Some(line) = summary_receipts(kind, value)? {
        return Ok(line);
    }
    if let Some(line) = summary_profiles(kind, value)? {
        return Ok(line);
    }
    Err(KernelError::invalid_harness("not a secrets artifact"))
}

fn summary_base(kind: &str, value: &PackedValue) -> Result<Option<String>> {
    Ok(Some(match kind {
        "secret-ref" => {
            let secret = parse_secret_ref(value)?;
            format!(
                "secret id={} scope={} commitment={} ref={} plaintext=redacted",
                secret.secret_id, secret.scope_ref, secret.commitment_ref, secret.secret_ref
            )
        }
        "confidential-label" => {
            let label = parse_confidential_label(value)?;
            format!(
                "confidential-label surface={} field={} classification={} ref={}",
                label.surface, label.field_path, label.classification, label.label_ref
            )
        }
        "encrypted-ref" => {
            let encrypted = parse_encrypted_ref(value)?;
            format!(
                "encrypted-ref ciphertext={} commitment={} ref={} authority=required",
                encrypted.ciphertext_ref, encrypted.commitment_ref, encrypted.encrypted_ref
            )
        }
        "redaction-marker" => {
            let marker = parse_redaction_marker(value)?;
            format!(
                "redaction-marker reason={} commitment={} ref={}",
                marker.reason, marker.commitment_ref, marker.marker_ref
            )
        }
        _ => return Ok(None),
    }))
}

fn summary_receipts(kind: &str, value: &PackedValue) -> Result<Option<String>> {
    Ok(Some(match kind {
        "reveal-receipt" => {
            let receipt = parse_reveal_receipt(value)?;
            let encrypted_ref = receipt.encrypted_ref.as_deref().unwrap_or("none");
            format!(
                "reveal-receipt decision={} purpose={} secret={} encrypted={} ref={}",
                receipt.decision, receipt.purpose, receipt.secret_ref, encrypted_ref, receipt.receipt_ref
            )
        }
        "decrypt-receipt" => {
            let receipt = parse_decrypt_receipt(value)?;
            format!(
                "decrypt-receipt decision={} purpose={} encrypted={} ref={}",
                receipt.decision, receipt.purpose, receipt.encrypted_ref, receipt.receipt_ref
            )
        }
        "redaction-transform-receipt" => {
            let receipt = parse_redaction_transform_receipt(value)?;
            format!(
                "redaction-transform decision={} source={} output={} ref={}",
                receipt.decision, receipt.source_ref, receipt.output_ref, receipt.receipt_ref
            )
        }
        "secret-cleanup-receipt" => {
            let receipt = parse_secret_cleanup_receipt(value)?;
            format!(
                "secret-cleanup decision={} secret={} tombstone={} ref={}",
                receipt.decision, receipt.secret_ref, receipt.tombstone_ref, receipt.receipt_ref
            )
        }
        _ => return Ok(None),
    }))
}

fn summary_profiles(kind: &str, value: &PackedValue) -> Result<Option<String>> {
    Ok(Some(match kind {
        "private-bundle-profile" => {
            let profile = parse_private_bundle_profile(value)?;
            format!(
                "private-bundle-profile profile={} encrypted={} gate-preserving={}",
                profile.profile_ref,
                profile.encrypted_refs.len(),
                profile.is_gate_preserving
            )
        }
        "commitment-replay-receipt" => {
            let receipt = parse_commitment_replay_receipt(value)?;
            format!(
                "commitment-replay decision={} expected={} actual={} ref={}",
                receipt.decision, receipt.expected_commitment_ref, receipt.actual_commitment_ref, receipt.receipt_ref
            )
        }
        _ => return Ok(None),
    }))
}

/// The passing confidentiality fixture report over `input`'s refs.
pub fn fixture_report_value(input: &FixtureReportInput<'_>) -> PackedValue {
    record(FIXTURE_REPORT_LABEL, vec![
        string(FIXTURE_REPORT_SCHEMA),
        record("decision", vec![string("pass")]),
        record("secret", vec![string(input.secret_ref)]),
        record("encrypted", vec![string(input.encrypted_ref)]),
        record("redaction", vec![string(input.marker_ref)]),
        record("reveal", vec![string(input.reveal_ref)]),
        record("decrypt", vec![string(input.decrypt_ref)]),
        record("replay", vec![string(input.replay_ref)]),
        record("cleanup", vec![string(input.cleanup_ref)]),
        record("private-bundle", vec![string(input.private_bundle_ref)]),
        checks_value(&[
            ("no-plaintext-default", "pass"),
            ("encrypted-ref-not-authority", "pass"),
            ("commitment-replay", "pass"),
            ("gate-preserving-redaction", "pass"),
        ]),
    ])
}

pub fn fixture_report_summary(value: &PackedValue) -> Result<String> {
    let fields = fields_of(value, FIXTURE_REPORT_LABEL, 11)?;
    require_schema(
        &fields[0],
        FIXTURE_REPORT_SCHEMA,
        molten_preserves_core::view::FieldLabel("secrets fixture report"),
    )?;
    let decision =
        read_string(&fields[1], "decision", molten_preserves_core::view::FieldLabel("secrets fixture decision"))?;
    let secret_ref = read_ref(&fields[2], "secret", molten_preserves_core::view::FieldLabel("secrets fixture secret"))?;
    let encrypted_ref =
        read_ref(&fields[3], "encrypted", molten_preserves_core::view::FieldLabel("secrets fixture encrypted"))?;
    Ok(format!(
        "secrets fixture decision={decision} secret={secret_ref} encrypted={encrypted_ref} plaintext=redacted ref={}",
        canonical_hash(value)
    ))
}

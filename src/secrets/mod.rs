//! `IOValue` shell over the secret policy kernel (`molten_catalog_upgrades_core::secrets`).
//!
//! The kernel owns the secret records, their validation, the decision cores, redaction, and the
//! summaries. This shell converts `IOValue` arguments and results, finds the value-order sensitive
//! marker a redaction reason names, renders redacted text, looks up the ledger artifact kind a
//! summary dispatches on, and runs the confidentiality fixture against an admitted retention store.

pub use molten_catalog_upgrades_core::secrets::CommitmentReplayInput;
pub use molten_catalog_upgrades_core::secrets::CommitmentReplayReceipt;
pub use molten_catalog_upgrades_core::secrets::ConfidentialLabel;
pub use molten_catalog_upgrades_core::secrets::ConfidentialLabelInput;
pub use molten_catalog_upgrades_core::secrets::DecryptReceipt;
pub use molten_catalog_upgrades_core::secrets::DecryptReceiptInput;
pub use molten_catalog_upgrades_core::secrets::EncryptedRef;
pub use molten_catalog_upgrades_core::secrets::EncryptedRefInput;
pub use molten_catalog_upgrades_core::secrets::PrivateBundleProfile;
pub use molten_catalog_upgrades_core::secrets::PrivateBundleProfileInput;
pub use molten_catalog_upgrades_core::secrets::RedactedValue;
pub use molten_catalog_upgrades_core::secrets::RedactionMarker;
pub use molten_catalog_upgrades_core::secrets::RedactionMarkerInput;
pub use molten_catalog_upgrades_core::secrets::RedactionTransformInput;
pub use molten_catalog_upgrades_core::secrets::RedactionTransformReceipt;
pub use molten_catalog_upgrades_core::secrets::RevealReceipt;
pub use molten_catalog_upgrades_core::secrets::RevealReceiptInput;
pub use molten_catalog_upgrades_core::secrets::SecretAccessBindingInput;
pub use molten_catalog_upgrades_core::secrets::SecretCleanupInput;
pub use molten_catalog_upgrades_core::secrets::SecretCleanupReceipt;
pub use molten_catalog_upgrades_core::secrets::SecretRedactionGateInput;
pub use molten_catalog_upgrades_core::secrets::SecretRef;
pub use molten_catalog_upgrades_core::secrets::SecretRefInput;
pub use molten_catalog_upgrades_core::secrets::SecretStateDecision;
pub use molten_catalog_upgrades_core::secrets::SecretsFixtureRun;
pub use molten_catalog_upgrades_core::secrets::evaluate_secret_access_binding;
pub use molten_catalog_upgrades_core::secrets::evaluate_secret_cleanup_admission;
pub use molten_catalog_upgrades_core::secrets::evaluate_secret_redaction_gate;
pub use molten_catalog_upgrades_core::secrets::fixture_field_labels;
use molten_catalog_upgrades_core::*;
use molten_preserves_core::model::*;

#[cfg(test)]
mod tests;

type IoValue = preserves::IOValue;
type Result<T, E = crate::error::Failure> = core::result::Result<T, E>;

fn packed(value: &IoValue) -> Result<PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

fn shell_value(value: molten_catalog_upgrades_core::failure::Result<PackedValue>) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(&value?)
}

pub fn confidential_label_value(input: &ConfidentialLabelInput) -> Result<IoValue> {
    shell_value(secrets::confidential_label_value(input))
}

pub fn parse_confidential_label(value: &IoValue) -> Result<ConfidentialLabel> {
    Ok(secrets::parse_confidential_label(&packed(value)?)?)
}

pub fn secret_ref_value(input: &SecretRefInput) -> Result<IoValue> {
    shell_value(secrets::secret_ref_value(input))
}

pub fn parse_secret_ref(value: &IoValue) -> Result<SecretRef> {
    Ok(secrets::parse_secret_ref(&packed(value)?)?)
}

pub fn encrypted_ref_value(input: &EncryptedRefInput) -> Result<IoValue> {
    shell_value(secrets::encrypted_ref_value(input))
}

pub fn parse_encrypted_ref(value: &IoValue) -> Result<EncryptedRef> {
    Ok(secrets::parse_encrypted_ref(&packed(value)?)?)
}

pub fn redaction_marker_value(input: &RedactionMarkerInput) -> Result<IoValue> {
    shell_value(secrets::redaction_marker_value(input))
}

pub fn parse_redaction_marker(value: &IoValue) -> Result<RedactionMarker> {
    Ok(secrets::parse_redaction_marker(&packed(value)?)?)
}

pub fn reveal_receipt_value(input: &RevealReceiptInput) -> Result<IoValue> {
    shell_value(secrets::reveal_receipt_value(input))
}

pub fn parse_reveal_receipt(value: &IoValue) -> Result<RevealReceipt> {
    Ok(secrets::parse_reveal_receipt(&packed(value)?)?)
}

pub fn decrypt_receipt_value(input: &DecryptReceiptInput) -> Result<IoValue> {
    shell_value(secrets::decrypt_receipt_value(input))
}

pub fn parse_decrypt_receipt(value: &IoValue) -> Result<DecryptReceipt> {
    Ok(secrets::parse_decrypt_receipt(&packed(value)?)?)
}

pub fn redaction_transform_receipt_value(input: &RedactionTransformInput) -> Result<IoValue> {
    shell_value(secrets::redaction_transform_receipt_value(input))
}

pub fn parse_redaction_transform_receipt(value: &IoValue) -> Result<RedactionTransformReceipt> {
    Ok(secrets::parse_redaction_transform_receipt(&packed(value)?)?)
}

pub fn commitment_replay_receipt_value(input: &CommitmentReplayInput) -> Result<IoValue> {
    shell_value(secrets::commitment_replay_receipt_value(input))
}

pub fn parse_commitment_replay_receipt(value: &IoValue) -> Result<CommitmentReplayReceipt> {
    Ok(secrets::parse_commitment_replay_receipt(&packed(value)?)?)
}

pub fn secret_cleanup_receipt_value(input: &SecretCleanupInput) -> Result<IoValue> {
    shell_value(secrets::secret_cleanup_receipt_value(input))
}

pub fn parse_secret_cleanup_receipt(value: &IoValue) -> Result<SecretCleanupReceipt> {
    Ok(secrets::parse_secret_cleanup_receipt(&packed(value)?)?)
}

pub fn private_bundle_profile_value(input: &PrivateBundleProfileInput) -> Result<IoValue> {
    shell_value(secrets::private_bundle_profile_value(input))
}

pub fn parse_private_bundle_profile(value: &IoValue) -> Result<PrivateBundleProfile> {
    Ok(secrets::parse_private_bundle_profile(&packed(value)?)?)
}

pub fn contains_secret_marker(value: &IoValue) -> Result<bool> {
    Ok(secrets::contains_secret_marker(&packed(value)?)?)
}

/// The token of `value`'s first structural sensitive marker. The `IOValue` walk visits sets and
/// dictionaries in Preserves value order, as the redaction reason requires.
fn first_sensitive_marker(value: &IoValue) -> Result<Option<String>> {
    Ok(crate::preserves_rail::find_sensitive_structural_marker(value)?.map(|marker| marker.token))
}

/// `value` itself, annotations included, when it carries no secret marker; otherwise its
/// redaction marker.
pub fn redacted_value(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<IoValue> {
    let view = redacted_view(value, redaction_profile_ref)?;
    match view.marker {
        Some(_) => crate::preserves_rail::iovalue_from_packed(&view.value),
        None => Ok(value.clone()),
    }
}

pub fn redacted_view(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<RedactedValue> {
    secrets::redacted_view(&packed(value)?, redaction_profile_ref, || first_sensitive_marker(value))
}

pub fn redacted_text(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<String> {
    crate::preserves_rail::to_text(&redacted_value(value, redaction_profile_ref)?)
}

/// The summary of a secret artifact, dispatched on its ledger artifact kind.
pub fn secrets_summary(value: &IoValue) -> Result<String> {
    let kind = crate::ledger::artifact_kind(value);
    Ok(secrets::secrets_summary(kind, &packed(value)?)?)
}

pub fn fixture_report_summary(value: &IoValue) -> Result<String> {
    Ok(secrets::fixture_report_summary(&packed(value)?)?)
}

/// Produces the confidentiality fixture using an explicitly admitted, isolated retention
/// scratch root. The caller owns the root's allocation and lifetime.
pub fn run_secrets_fixture(retention_root: &std::path::Path) -> Result<SecretsFixtureRun> {
    let fixture = secrets::secrets_fixture()?;
    let retention = crate::retention::evaluate(crate::retention::EvaluationInput {
        root: retention_root,
        object_ref: &fixture.secret.secret_ref,
        object_kind: "secret-ref",
        retention_class: molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF,
        action: molten_retention_core::vocab::ACTION_REDACT,
        requester_ref: &fixture.requester_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &fixture.policy_refs,
        evidence_refs: &fixture.evidence_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })?;
    let tombstone = retention
        .tombstone
        .as_ref()
        .ok_or_else(|| crate::error::Failure::invalid_harness("secrets cleanup retention missing tombstone"))?;
    Ok(secrets::complete_secrets_fixture(fixture, &retention.receipt, tombstone)?)
}

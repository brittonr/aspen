//! `IOValue` shell over the secret policy kernel (`molten_catalog_upgrades_core::vault`).
//!
//! The kernel owns the secret records, their validation, the decision cores, redaction, and the
//! summaries. This shell converts `IOValue` arguments and results, finds the value-order sensitive
//! marker a redaction reason names, renders redacted text, looks up the ledger artifact kind a
//! summary dispatches on, and runs the confidentiality fixture against an admitted retention store.

mod record_exports {
    pub use molten_catalog_upgrades_core::vault::CommitmentReplayInput;
    pub use molten_catalog_upgrades_core::vault::CommitmentReplayReceipt;
    pub use molten_catalog_upgrades_core::vault::ConfidentialLabel;
    pub use molten_catalog_upgrades_core::vault::ConfidentialLabelInput;
    pub use molten_catalog_upgrades_core::vault::DecryptReceipt;
    pub use molten_catalog_upgrades_core::vault::DecryptReceiptInput;
    pub use molten_catalog_upgrades_core::vault::EncryptedRef;
    pub use molten_catalog_upgrades_core::vault::EncryptedRefInput;
    pub use molten_catalog_upgrades_core::vault::PrivateBundleProfile;
    pub use molten_catalog_upgrades_core::vault::PrivateBundleProfileInput;
}

mod receipt_exports {
    pub use molten_catalog_upgrades_core::vault::RedactedValue;
    pub use molten_catalog_upgrades_core::vault::RedactionMarker;
    pub use molten_catalog_upgrades_core::vault::RedactionMarkerInput;
    pub use molten_catalog_upgrades_core::vault::RedactionTransformInput;
    pub use molten_catalog_upgrades_core::vault::RedactionTransformReceipt;
    pub use molten_catalog_upgrades_core::vault::RevealReceipt;
    pub use molten_catalog_upgrades_core::vault::RevealReceiptInput;
    pub use molten_catalog_upgrades_core::vault::SecretAccessBindingInput;
    pub use molten_catalog_upgrades_core::vault::SecretCleanupInput;
    pub use molten_catalog_upgrades_core::vault::SecretCleanupReceipt;
}

mod gate_exports {
    pub use molten_catalog_upgrades_core::vault::SecretRedactionGateInput;
    pub use molten_catalog_upgrades_core::vault::SecretRef;
    pub use molten_catalog_upgrades_core::vault::SecretRefInput;
    pub use molten_catalog_upgrades_core::vault::SecretStateDecision;
    pub use molten_catalog_upgrades_core::vault::SecretsFixtureRun;
    pub use molten_catalog_upgrades_core::vault::evaluate_secret_access_binding;
    pub use molten_catalog_upgrades_core::vault::evaluate_secret_cleanup_admission;
    pub use molten_catalog_upgrades_core::vault::evaluate_secret_redaction_gate;
    pub use molten_catalog_upgrades_core::vault::fixture_field_labels;
}

use molten_catalog_upgrades_core::*;
use molten_preserves_core::model::*;

pub use self::gate_exports::*;
pub use self::receipt_exports::*;
pub use self::record_exports::*;

#[cfg(test)]
mod tests;

type IoValue = preserves::IOValue;
type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;

fn packed(value: &IoValue) -> Result<PackedValue> {
    crate::codec::packed_from_iovalue(value)
}

fn shell_value(value: molten_catalog_upgrades_core::failure::Result<PackedValue>) -> Result<IoValue> {
    crate::codec::iovalue_from_packed(&value?)
}

mod primary_codecs {
    use super::*;

    pub fn confidential_label_value(input: &ConfidentialLabelInput) -> Result<IoValue> {
        shell_value(vault::confidential_label_value(input))
    }

    pub fn parse_confidential_label(value: &IoValue) -> Result<ConfidentialLabel> {
        Ok(vault::parse_confidential_label(&packed(value)?)?)
    }

    pub fn secret_ref_value(input: &SecretRefInput) -> Result<IoValue> {
        shell_value(vault::secret_ref_value(input))
    }

    pub fn parse_secret_ref(value: &IoValue) -> Result<SecretRef> {
        Ok(vault::parse_secret_ref(&packed(value)?)?)
    }

    pub fn encrypted_ref_value(input: &EncryptedRefInput) -> Result<IoValue> {
        shell_value(vault::encrypted_ref_value(input))
    }

    pub fn parse_encrypted_ref(value: &IoValue) -> Result<EncryptedRef> {
        Ok(vault::parse_encrypted_ref(&packed(value)?)?)
    }

    pub fn redaction_marker_value(input: &RedactionMarkerInput) -> Result<IoValue> {
        shell_value(vault::redaction_marker_value(input))
    }

    pub fn parse_redaction_marker(value: &IoValue) -> Result<RedactionMarker> {
        Ok(vault::parse_redaction_marker(&packed(value)?)?)
    }

    pub fn reveal_receipt_value(input: &RevealReceiptInput) -> Result<IoValue> {
        shell_value(vault::reveal_receipt_value(input))
    }

    pub fn parse_reveal_receipt(value: &IoValue) -> Result<RevealReceipt> {
        Ok(vault::parse_reveal_receipt(&packed(value)?)?)
    }
}

mod attest_codecs {
    use super::*;

    pub fn decrypt_receipt_value(input: &DecryptReceiptInput) -> Result<IoValue> {
        shell_value(vault::decrypt_receipt_value(input))
    }

    pub fn parse_decrypt_receipt(value: &IoValue) -> Result<DecryptReceipt> {
        Ok(vault::parse_decrypt_receipt(&packed(value)?)?)
    }

    pub fn redaction_transform_receipt_value(input: &RedactionTransformInput) -> Result<IoValue> {
        shell_value(vault::redaction_transform_receipt_value(input))
    }

    pub fn parse_redaction_transform_receipt(value: &IoValue) -> Result<RedactionTransformReceipt> {
        Ok(vault::parse_redaction_transform_receipt(&packed(value)?)?)
    }

    pub fn commitment_replay_receipt_value(input: &CommitmentReplayInput) -> Result<IoValue> {
        shell_value(vault::commitment_replay_receipt_value(input))
    }

    pub fn parse_commitment_replay_receipt(value: &IoValue) -> Result<CommitmentReplayReceipt> {
        Ok(vault::parse_commitment_replay_receipt(&packed(value)?)?)
    }

    pub fn secret_cleanup_receipt_value(input: &SecretCleanupInput) -> Result<IoValue> {
        shell_value(vault::secret_cleanup_receipt_value(input))
    }

    pub fn parse_secret_cleanup_receipt(value: &IoValue) -> Result<SecretCleanupReceipt> {
        Ok(vault::parse_secret_cleanup_receipt(&packed(value)?)?)
    }

    pub fn private_bundle_profile_value(input: &PrivateBundleProfileInput) -> Result<IoValue> {
        shell_value(vault::private_bundle_profile_value(input))
    }

    pub fn parse_private_bundle_profile(value: &IoValue) -> Result<PrivateBundleProfile> {
        Ok(vault::parse_private_bundle_profile(&packed(value)?)?)
    }
}

pub use self::attest_codecs::*;
pub use self::primary_codecs::*;

pub fn contains_secret_marker(value: &IoValue) -> Result<bool> {
    Ok(vault::contains_secret_marker(&packed(value)?)?)
}

/// The token of `value`'s first structural sensitive marker. The `IOValue` walk visits sets and
/// dictionaries in Preserves value order, as the redaction reason requires.
fn first_sensitive_marker(value: &IoValue) -> Result<Option<String>> {
    Ok(crate::codec::find_sensitive_structural_marker(value)?.map(|marker| marker.token))
}

/// `value` itself, annotations included, when it carries no secret marker; otherwise its
/// redaction marker.
pub fn redacted_value(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<IoValue> {
    let view = redacted_view(value, redaction_profile_ref)?;
    match view.marker {
        Some(_) => crate::codec::iovalue_from_packed(&view.value),
        None => Ok(value.clone()),
    }
}

pub fn redacted_view(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<RedactedValue> {
    vault::redacted_view(&packed(value)?, redaction_profile_ref, || first_sensitive_marker(value))
}

pub fn redacted_text(value: &IoValue, redaction_profile_ref: Option<&str>) -> Result<String> {
    crate::codec::to_text(&redacted_value(value, redaction_profile_ref)?)
}

/// The summary of a secret artifact, dispatched on its ledger artifact kind.
pub fn secrets_summary(value: &IoValue) -> Result<String> {
    let kind = crate::journal::artifact_kind(value);
    Ok(vault::secrets_summary(kind, &packed(value)?)?)
}

pub fn fixture_report_summary(value: &IoValue) -> Result<String> {
    Ok(vault::fixture_report_summary(&packed(value)?)?)
}

/// Produces the confidentiality fixture using an explicitly admitted, isolated retention
/// scratch root. The caller owns the root's allocation and lifetime.
pub fn run_secrets_fixture(retention_root: &std::path::Path) -> Result<SecretsFixtureRun> {
    let fixture = vault::secrets_fixture()?;
    let retention = crate::custody::evaluate(crate::custody::EvaluationInput {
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
        .ok_or_else(|| crate::failures::Failure::invalid_harness("secrets cleanup retention missing tombstone"))?;
    debug_assert!(!fixture.secret.secret_ref.is_empty());
    debug_assert!(!fixture.requester_ref.is_empty());
    Ok(vault::complete_secrets_fixture(fixture, &retention.receipt, tombstone)?)
}

//! The confidentiality fixture: every secret record kind, built from fixed inputs, plus a cleanup
//! bound to the retention receipt and tombstone the shell's retention store issued for the secret.
//!
//! [`secrets_fixture`] builds everything that needs no store; the shell evaluates retention for
//! [`SecretsFixture::secret`] and hands the receipt and tombstone to [`complete_secrets_fixture`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod stages;

use molten_preserves_core::model::*;

use crate::failure::*;
use crate::vault::lexicon::*;
use crate::vault::rules::*;
use crate::vault::*;

type Receipt = molten_retention_core::holds::verdict::Receipt;
type Tombstone = molten_retention_core::holds::verdict::Tombstone;

const EVIDENCE_LABEL: &str = "secrets fixture evidence";

/// The fixture records that need no store, and the refs its retention request cites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretsFixture {
    pub secret: SecretRef,
    pub requester_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    authority_refs: Vec<String>,
    labels: Vec<ConfidentialLabel>,
    encrypted: EncryptedRef,
    marker: RedactionMarker,
    transform: RedactionTransformReceipt,
    reveal_denied: RevealReceipt,
    reveal_pass: RevealReceipt,
    decrypt_denied: DecryptReceipt,
    decrypt_pass: DecryptReceipt,
    replay: CommitmentReplayReceipt,
    private_bundle: PrivateBundleProfile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretsFixtureRun {
    pub value: PackedValue,
    pub report_ref: String,
    pub secret: SecretRef,
    pub encrypted: EncryptedRef,
    pub marker: RedactionMarker,
    pub transform: RedactionTransformReceipt,
    pub reveal_denied: RevealReceipt,
    pub reveal_pass: RevealReceipt,
    pub decrypt_denied: DecryptReceipt,
    pub decrypt_pass: DecryptReceipt,
    pub replay: CommitmentReplayReceipt,
    pub cleanup: SecretCleanupReceipt,
    pub private_bundle: PrivateBundleProfile,
    pub evidence_values: Vec<PackedValue>,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn secrets_fixture() -> Result<SecretsFixture> {
    let labels = fixture_field_labels()?;
    let refs = stages::fixture_refs();
    let secret = stages::fixture_secret(&labels, &refs)?;
    let encrypted = stages::fixture_encrypted(&refs)?;
    let (marker, transform) = stages::fixture_redaction()?;
    let (reveal_denied, reveal_pass) = stages::fixture_reveals(&secret, &encrypted, &refs)?;
    let (decrypt_denied, decrypt_pass) = stages::fixture_decrypts(&encrypted, &refs, &reveal_pass)?;
    let replay = stages::fixture_replay(&encrypted, &refs)?;
    let private_bundle = parse_private_bundle_profile(&private_bundle_profile_value(&PrivateBundleProfileInput {
        profile_ref: fixture_ref("private-bundle-profile"),
        encrypted_refs: vec![encrypted.encrypted_ref.clone()],
        reveal_receipt_refs: vec![reveal_pass.receipt_ref.clone()],
        transform_receipt_ref: transform.receipt_ref.clone(),
        is_gate_preserving: true,
    })?)?;
    debug_assert!(!labels.is_empty());
    debug_assert_eq!(reveal_pass.decision, "pass");
    Ok(SecretsFixture {
        secret,
        requester_ref: fixture_ref("requester"),
        policy_refs: refs.policy,
        evidence_refs: refs.evidence,
        authority_refs: refs.authority,
        labels,
        encrypted,
        marker,
        transform,
        reveal_denied,
        reveal_pass,
        decrypt_denied,
        decrypt_pass,
        replay,
        private_bundle,
    })
}

fn fixture_cleanup(fixture: &SecretsFixture, receipt: &Receipt, tombstone: &Tombstone) -> Result<SecretCleanupReceipt> {
    let value = secret_cleanup_receipt_value(&SecretCleanupInput {
        secret_ref: fixture.secret.secret_ref.clone(),
        revocation_ref: fixture_ref("secret-revocation"),
        tombstone_ref: tombstone.tombstone_ref.clone(),
        retention_refs: vec![receipt.receipt_ref.clone()],
        retention_receipts: vec![receipt.value.clone()],
        retention_tombstones: vec![tombstone.value.clone()],
        authority_refs: fixture.authority_refs.clone(),
        policy_refs: fixture.policy_refs.clone(),
    })?;
    parse_secret_cleanup_receipt(&value)
}

/// Every fixture record value, in the order the fixture emits them.
fn evidence_values(
    fixture: &SecretsFixture,
    cleanup: &SecretCleanupReceipt,
    receipt: &Receipt,
    tombstone: &Tombstone,
) -> Result<Vec<PackedValue>> {
    let records = [
        &fixture.secret.value,
        &fixture.encrypted.value,
        &fixture.marker.value,
        &fixture.transform.value,
        &fixture.reveal_denied.value,
        &fixture.reveal_pass.value,
        &fixture.decrypt_denied.value,
        &fixture.decrypt_pass.value,
        &fixture.replay.value,
        &receipt.value,
        &cleanup.value,
        &fixture.private_bundle.value,
        &tombstone.value,
    ];
    let mut values = Vec::new();
    for value in fixture.labels.iter().map(|label| &label.value).chain(records) {
        molten_preserves_core::bounded::push(&mut values, value.clone(), MAX_SECRET_MARKERS, EVIDENCE_LABEL)?;
    }
    debug_assert_eq!(values.len(), fixture.labels.len().saturating_add(records.len()));
    debug_assert_eq!(records.len(), 13);
    Ok(values)
}

/// Completes the fixture with the cleanup bound to the secret's retention `receipt` and
/// `tombstone`, the fixture report, and every record value.
pub fn complete_secrets_fixture(
    fixture: SecretsFixture,
    receipt: &Receipt,
    tombstone: &Tombstone,
) -> Result<SecretsFixtureRun> {
    let cleanup = fixture_cleanup(&fixture, receipt, tombstone)?;
    let report = fixture_report_value(&FixtureReportInput {
        secret_ref: &fixture.secret.secret_ref,
        encrypted_ref: &fixture.encrypted.encrypted_ref,
        marker_ref: &fixture.marker.marker_ref,
        reveal_ref: &fixture.reveal_pass.receipt_ref,
        decrypt_ref: &fixture.decrypt_pass.receipt_ref,
        replay_ref: &fixture.replay.receipt_ref,
        cleanup_ref: &cleanup.receipt_ref,
        private_bundle_ref: &fixture.private_bundle.profile_ref,
    });
    let mut evidence_values = evidence_values(&fixture, &cleanup, receipt, tombstone)?;
    molten_preserves_core::bounded::push(&mut evidence_values, report.clone(), MAX_SECRET_MARKERS, EVIDENCE_LABEL)?;
    debug_assert!(!cleanup.receipt_ref.is_empty());
    debug_assert!(!evidence_values.is_empty());
    Ok(SecretsFixtureRun {
        report_ref: molten_preserves_core::build::canonical_hash(&report),
        value: report,
        secret: fixture.secret,
        encrypted: fixture.encrypted,
        marker: fixture.marker,
        transform: fixture.transform,
        reveal_denied: fixture.reveal_denied,
        reveal_pass: fixture.reveal_pass,
        decrypt_denied: fixture.decrypt_denied,
        decrypt_pass: fixture.decrypt_pass,
        replay: fixture.replay,
        cleanup,
        private_bundle: fixture.private_bundle,
        evidence_values,
    })
}

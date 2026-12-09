//! Secret policy kernel: confidential labels, secret and encrypted references, redaction markers
//! and transforms, reveal/decrypt/replay/cleanup receipts, private bundle profiles, the decision
//! cores that bind them, redaction, and artifact summaries.
//!
//! Every builder validates its input and returns the canonical `PackedValue`; every parser returns
//! the parsed record with its `blake3:` identity. Denials render the messages the `molten` shell
//! rendered before the extraction. The shell (`src/secrets/`) keeps the `IOValue` facade, text
//! syntax, the ledger artifact-kind lookup, and the confidentiality fixture's retention store.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod forms;
mod grammar;
mod lexicon;
mod lines;
mod rules;
mod sample;
mod upkeep;
mod veil;
mod warrant;

#[cfg(test)]
mod tests;

pub use forms::ConfidentialLabel;
pub use forms::ConfidentialLabelInput;
pub use forms::EncryptedRef;
pub use forms::EncryptedRefInput;
pub use forms::RedactionMarker;
pub use forms::RedactionMarkerInput;
pub use forms::RedactionTransformInput;
pub use forms::RedactionTransformReceipt;
pub use forms::SecretRef;
pub use forms::SecretRefInput;
pub use forms::confidential_label_value;
pub use forms::encrypted_ref_value;
pub use forms::fixture_field_labels;
pub use forms::parse_confidential_label;
pub use forms::parse_encrypted_ref;
pub use forms::parse_redaction_marker;
pub use forms::parse_redaction_transform_receipt;
pub use forms::parse_secret_ref;
pub use forms::redaction_marker_value;
pub use forms::redaction_transform_receipt_value;
pub use forms::secret_ref_value;
pub use lexicon::SECRET_ACCESS_DECRYPT_COMMITMENT_MISMATCH;
pub use lexicon::SECRET_ACCESS_DECRYPT_ENCRYPTED_MISMATCH;
pub use lexicon::SECRET_ACCESS_DECRYPT_FAILED;
pub use lexicon::SECRET_ACCESS_DECRYPT_REVEAL_MISMATCH;
pub use lexicon::SECRET_ACCESS_PLAINTEXT_MISMATCH;
pub use lexicon::SECRET_ACCESS_REVEAL_COMMITMENT_MISMATCH;
pub use lexicon::SECRET_ACCESS_REVEAL_ENCRYPTED_MISMATCH;
pub use lexicon::SECRET_ACCESS_REVEAL_FAILED;
pub use lexicon::SECRET_ACCESS_REVEAL_MISSING;
pub use lexicon::SECRET_ACCESS_REVEAL_SECRET_MISMATCH;
pub use lexicon::SECRET_REDACTION_PROFILE_DIAGNOSTIC_ONLY;
pub use lexicon::SECRET_REDACTION_PROFILE_TRANSFORM_MISMATCH;
pub use lexicon::SENSITIVE_RECORD_LABELS;
pub use lines::FixtureReportInput;
pub use lines::fixture_report_summary;
pub use lines::fixture_report_value;
pub use lines::secrets_summary;
pub use rules::SecretStateDecision;
pub use sample::SecretsFixture;
pub use sample::SecretsFixtureRun;
pub use sample::complete_secrets_fixture;
pub use sample::secrets_fixture;
pub use upkeep::CommitmentReplayInput;
pub use upkeep::CommitmentReplayReceipt;
pub use upkeep::PrivateBundleProfile;
pub use upkeep::PrivateBundleProfileInput;
pub use upkeep::SecretCleanupInput;
pub use upkeep::SecretCleanupReceipt;
pub use upkeep::commitment_replay_receipt_value;
pub use upkeep::evaluate_secret_cleanup_admission;
pub use upkeep::parse_commitment_replay_receipt;
pub use upkeep::parse_private_bundle_profile;
pub use upkeep::parse_secret_cleanup_receipt;
pub use upkeep::private_bundle_profile_value;
pub use upkeep::secret_cleanup_receipt_value;
pub use veil::RedactedValue;
pub use veil::contains_secret_marker;
pub use veil::redacted_value;
pub use veil::redacted_view;
pub use warrant::DecryptReceipt;
pub use warrant::DecryptReceiptInput;
pub use warrant::RevealReceipt;
pub use warrant::RevealReceiptInput;
pub use warrant::SecretAccessBindingInput;
pub use warrant::SecretRedactionGateInput;
pub use warrant::decrypt_receipt_value;
pub use warrant::evaluate_secret_access_binding;
pub use warrant::evaluate_secret_redaction_gate;
pub use warrant::parse_decrypt_receipt;
pub use warrant::parse_reveal_receipt;
pub use warrant::reveal_receipt_value;

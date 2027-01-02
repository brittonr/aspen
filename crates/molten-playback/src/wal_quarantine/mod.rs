//! Fail-closed WAL quarantine record construction and verification for continuous-daemon
//! `--unclean-restart classify-v2` recovery.
//!
//! Emits canonical Preserves `<wal-quarantine-record-v1 ...>` records when durable WAL/Redb
//! inspection observes corruption, truncation, checksum mismatch, startup/current-run binding
//! mismatch, tampered startup evidence, or an unknown adapter crash class.

// r[impl molten.node.unclean_run_classification_v2]

use super::*;

/// Canonical schema identifier for fail-closed WAL quarantine records.
pub const WAL_QUARANTINE_SCHEMA_V1: &str = "aspen.wal-quarantine-record.v1";
/// Canonical Preserves record label for fail-closed WAL quarantine records.
pub const WAL_QUARANTINE_RECORD_LABEL: &str = "wal-quarantine-record-v1";
const WAL_QUARANTINE_FIELD_COUNT: usize = 9;
/// Maximum number of evidence content refs admitted in one WAL quarantine record.
pub const MAX_WAL_QUARANTINE_EVIDENCE_REFS: usize = 256;

/// Reason a continuous-daemon WAL store or unclean restart entered fail-closed quarantine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum WalQuarantineReason {
    /// A WAL intent file or Redb database frame was truncated, empty, or structurally corrupt.
    CorruptOrTruncatedWalFrame,
    /// A WAL intent record's stored BLAKE3 checksum did not match its canonical body.
    ChecksumMismatch,
    /// A WAL intent or current-run binding did not match the interrupted startup receipt.
    StartupBindingMismatch,
    /// The startup receipt was unreadable or tampered.
    TamperedStartupReceipt,
    /// One or more started runtime adapters have an unknown crash class.
    UnknownAdapterCrashClass,
    /// A leftover control-service lock was corrupt or bound to another startup.
    ServiceLockBindingMismatch,
}

impl WalQuarantineReason {
    /// Canonical stable string identifier for wire/receipt serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CorruptOrTruncatedWalFrame => "corrupt-or-truncated-wal-frame",
            Self::ChecksumMismatch => "checksum-mismatch",
            Self::StartupBindingMismatch => "startup-binding-mismatch",
            Self::TamperedStartupReceipt => "tampered-startup-receipt",
            Self::UnknownAdapterCrashClass => "unknown-adapter-crash-class",
            Self::ServiceLockBindingMismatch => "service-lock-binding-mismatch",
        }
    }

    /// Parses a canonical reason label, rejecting unrecognized labels fail-closed.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "corrupt-or-truncated-wal-frame" => Ok(Self::CorruptOrTruncatedWalFrame),
            "checksum-mismatch" => Ok(Self::ChecksumMismatch),
            "startup-binding-mismatch" => Ok(Self::StartupBindingMismatch),
            "tampered-startup-receipt" => Ok(Self::TamperedStartupReceipt),
            "unknown-adapter-crash-class" => Ok(Self::UnknownAdapterCrashClass),
            "service-lock-binding-mismatch" => Ok(Self::ServiceLockBindingMismatch),
            other => Err(molten_node_host::error::Failure::invalid_harness(format!(
                "unsupported WAL quarantine reason '{other}'"
            ))),
        }
    }
}

/// Inputs for building a fail-closed [`WalQuarantineRecord`].
#[derive(Clone, Debug)]
pub struct WalQuarantineInput<'a> {
    pub node_id: &'a str,
    pub startup_receipt_ref: Option<&'a str>,
    pub run_ref: Option<&'a str>,
    pub wal_store_locator: &'a str,
    pub reason: WalQuarantineReason,
    pub detail: &'a str,
    pub failed_record_id: Option<&'a str>,
    pub evidence_refs: &'a [String],
}

/// Verified fail-closed WAL quarantine record produced when `classify-v2` refuses silent recovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WalQuarantineRecord {
    pub quarantine_ref: String,
    pub node_id: String,
    pub startup_receipt_ref: Option<String>,
    pub run_ref: Option<String>,
    pub wal_store_locator: String,
    pub reason: WalQuarantineReason,
    pub detail: String,
    pub failed_record_id: Option<String>,
    pub evidence_refs: Vec<String>,
    pub is_fail_closed: bool,
    pub record_value: IoValue,
}

/// Builds and hashes a canonical fail-closed `<wal-quarantine-record-v1 ...>` record.
pub fn build_wal_quarantine_record(input: &WalQuarantineInput<'_>) -> Result<WalQuarantineRecord> {
    if input.node_id.trim().is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("wal quarantine node_id must be non-empty"));
    }
    if input.wal_store_locator.trim().is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "wal quarantine wal_store_locator must be non-empty",
        ));
    }
    if input.detail.trim().is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("wal quarantine detail must be non-empty"));
    }
    if let Some(startup_ref) = input.startup_receipt_ref {
        validate_content_ref(startup_ref)?;
    }
    if let Some(run_ref) = input.run_ref {
        validate_content_ref(run_ref)?;
    }
    if input.evidence_refs.len() > MAX_WAL_QUARANTINE_EVIDENCE_REFS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "wal quarantine evidence_refs exceeds maximum capacity of {MAX_WAL_QUARANTINE_EVIDENCE_REFS}"
        )));
    }
    for evidence_ref in input.evidence_refs {
        validate_content_ref(evidence_ref)?;
    }

    let record_value = record(WAL_QUARANTINE_RECORD_LABEL, vec![
        string(WAL_QUARANTINE_SCHEMA_V1),
        record("node-id", vec![string(input.node_id)]),
        record("startup", vec![optional_string_value(input.startup_receipt_ref)]),
        record("run", vec![optional_string_value(input.run_ref)]),
        record("wal-store", vec![string(input.wal_store_locator)]),
        record("reason", vec![string(input.reason.as_str())]),
        record("detail", vec![string(input.detail)]),
        record("failed-record", vec![optional_string_value(input.failed_record_id)]),
        record("evidence", vec![sequence(input.evidence_refs.iter().map(string).collect())]),
    ]);
    let quarantine_ref = canonical_hash(&record_value)?;
    debug_assert!(!quarantine_ref.is_empty());
    debug_assert!(input.evidence_refs.len() <= MAX_WAL_QUARANTINE_EVIDENCE_REFS);
    Ok(WalQuarantineRecord {
        quarantine_ref,
        node_id: input.node_id.to_owned(),
        startup_receipt_ref: input.startup_receipt_ref.map(str::to_owned),
        run_ref: input.run_ref.map(str::to_owned),
        wal_store_locator: input.wal_store_locator.to_owned(),
        reason: input.reason,
        detail: input.detail.to_owned(),
        failed_record_id: input.failed_record_id.map(str::to_owned),
        evidence_refs: input.evidence_refs.to_vec(),
        is_fail_closed: true,
        record_value,
    })
}

/// Parses and validates a canonical `<wal-quarantine-record-v1 ...>` record fail-closed.
pub fn parse_wal_quarantine_record(value: &IoValue) -> Result<WalQuarantineRecord> {
    let quarantine_ref = canonical_hash(value)?;
    let fields = value
        .collect_simple_record(WAL_QUARANTINE_RECORD_LABEL, Some(WAL_QUARANTINE_FIELD_COUNT))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected <wal-quarantine-record-v1 ...>"))?;
    let schema = require_plain_string(&fields[0], "wal-quarantine.schema")?;
    if schema != WAL_QUARANTINE_SCHEMA_V1 {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "unsupported WAL quarantine schema '{schema}'"
        )));
    }
    let node_id = require_tagged_non_empty(&fields[1], "node-id")?;
    let startup_receipt_ref = require_tagged_optional_ref(&fields[2], "startup")?;
    let run_ref = require_tagged_optional_ref(&fields[3], "run")?;
    let wal_store_locator = require_tagged_non_empty(&fields[4], "wal-store")?;
    let reason = WalQuarantineReason::parse(&require_tagged_non_empty(&fields[5], "reason")?)?;
    let detail = require_tagged_non_empty(&fields[6], "detail")?;
    let failed_record_id = require_tagged_optional_string(&fields[7], "failed-record")?;
    let evidence_refs = require_tagged_ref_sequence(&fields[8], "evidence")?;
    debug_assert_eq!(fields.fields_iter().count(), WAL_QUARANTINE_FIELD_COUNT);
    debug_assert!(!quarantine_ref.is_empty());
    Ok(WalQuarantineRecord {
        quarantine_ref,
        node_id,
        startup_receipt_ref,
        run_ref,
        wal_store_locator,
        reason,
        detail,
        failed_record_id,
        evidence_refs,
        is_fail_closed: true,
        record_value: value.clone(),
    })
}

fn optional_string_value(value: Option<&str>) -> IoValue {
    match value {
        Some(text) => record("some", vec![string(text)]),
        None => record("none", Vec::new()),
    }
}

fn require_plain_string(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|s| s.as_ref().to_owned())
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected string for {field}")))
}

fn require_tagged_non_empty(value: &PreservesValue<IoValue>, tag: &str) -> Result<String> {
    let inner = value
        .collect_simple_record(tag, Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <{tag} ...>")))?;
    let text = require_plain_string(&inner[0], tag)?;
    if text.trim().is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!("{tag} must be non-empty")));
    }
    Ok(text)
}

fn require_tagged_optional_string(value: &PreservesValue<IoValue>, tag: &str) -> Result<Option<String>> {
    let inner = value
        .collect_simple_record(tag, Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <{tag} ...>")))?;
    if inner[0].collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some = inner[0]
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <some>/<none> in {tag}")))?;
    Ok(Some(require_plain_string(&some[0], tag)?))
}

fn require_tagged_optional_ref(value: &PreservesValue<IoValue>, tag: &str) -> Result<Option<String>> {
    let parsed = require_tagged_optional_string(value, tag)?;
    if let Some(reference) = parsed.as_deref() {
        validate_content_ref(reference)?;
    }
    Ok(parsed)
}

fn require_tagged_ref_sequence(value: &PreservesValue<IoValue>, tag: &str) -> Result<Vec<String>> {
    let inner = value
        .collect_simple_record(tag, Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <{tag} ...>")))?;
    let items = inner[0]
        .as_sequence()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected sequence for {tag}")))?;
    let mut out = Vec::new();
    for item in items {
        if out.len() >= MAX_WAL_QUARANTINE_EVIDENCE_REFS {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "{tag} exceeds maximum capacity of {MAX_WAL_QUARANTINE_EVIDENCE_REFS} entries"
            )));
        }
        let reference = require_plain_string(&item, tag)?;
        validate_content_ref(&reference)?;
        out.push(reference);
    }
    debug_assert!(out.len() <= MAX_WAL_QUARANTINE_EVIDENCE_REFS);
    debug_assert!(out.iter().all(|reference| !reference.is_empty()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wal_quarantine_record_round_trips_and_rejects_tampering() {
        // r[verify molten.node.unclean_run_classification_v2]
        let built = build_wal_quarantine_record(&WalQuarantineInput {
            node_id: "node:continuous-1",
            startup_receipt_ref: Some(DEFAULT_ARTIFACT_REF),
            run_ref: Some(DEFAULT_CLOSURE_REF),
            wal_store_locator: "control/service/wal-intents",
            reason: WalQuarantineReason::CorruptOrTruncatedWalFrame,
            detail: "truncated WAL intent frame intent-42",
            failed_record_id: Some("intent-42"),
            evidence_refs: &[DEFAULT_RUNTIME_REF.to_owned()],
        })
        .expect("build WAL quarantine record");

        assert!(built.is_fail_closed);
        assert!(built.quarantine_ref.starts_with("blake3:"));
        let parsed = parse_wal_quarantine_record(&built.record_value).expect("parse WAL quarantine record");
        assert_eq!(parsed, built);

        let bad_reason = record(WAL_QUARANTINE_RECORD_LABEL, vec![
            string(WAL_QUARANTINE_SCHEMA_V1),
            record("node-id", vec![string("node:continuous-1")]),
            record("startup", vec![record("none", Vec::new())]),
            record("run", vec![record("none", Vec::new())]),
            record("wal-store", vec![string("control/service/wal-intents")]),
            record("reason", vec![string("silently-ignored")]),
            record("detail", vec![string("invalid")]),
            record("failed-record", vec![record("none", Vec::new())]),
            record("evidence", vec![sequence(Vec::new())]),
        ]);
        assert!(parse_wal_quarantine_record(&bad_reason).is_err());
    }
}

//! Capability-rooted durable WAL intent records and read-only verification for `classify-v2`.
//!
//! Every durable WAL intent carries a canonical BLAKE3 checksum over its body and binds the
//! interrupted run's startup receipt ref. Cleanly committed local intents (node metadata, Raft
//! log/hard-state, local dataspace checkpoints) are reconcilable; persisted pre-effect external
//! intents lacking a terminal completion receipt are projected strictly as `Uncertain` without
//! silent replay; any corruption, truncation, checksum mismatch, or startup mismatch fails closed.

// r[impl molten.node.unclean_run_classification_v2]

#[path = "wal/inspect.rs"]
mod inspect;

const WAL_INTENT_RECORD_LABEL: &str = "node-wal-intent-v1";

/// Durable subsystem domain owned by a continuous-daemon WAL intent record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WalIntentDomain {
    NodeMetadata,
    RaftLogHardState,
    LocalDataspaceCheckpoint,
    ExternalEffect,
}

impl WalIntentDomain {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NodeMetadata => "node-metadata",
            Self::RaftLogHardState => "raft-log-hard-state",
            Self::LocalDataspaceCheckpoint => "local-dataspace-checkpoint",
            Self::ExternalEffect => "external-effect",
        }
    }

    pub fn parse(raw: &str) -> crate::failures::Result<Self> {
        match raw {
            "node-metadata" => Ok(Self::NodeMetadata),
            "raft-log-hard-state" => Ok(Self::RaftLogHardState),
            "local-dataspace-checkpoint" => Ok(Self::LocalDataspaceCheckpoint),
            "external-effect" => Ok(Self::ExternalEffect),
            other => Err(crate::failures::Failure::invalid_harness(format!("unknown WAL intent domain `{other}`"))),
        }
    }

    #[must_use]
    pub const fn is_local_reconcilable(self) -> bool {
        !matches!(self, Self::ExternalEffect)
    }
}

/// Lifecycle state of one durable WAL intent record at crash time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WalIntentState {
    CommittedLocal,
    PreEffectPending,
    CompletedExternal,
}

impl WalIntentState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommittedLocal => "committed-local",
            Self::PreEffectPending => "pre-effect-pending",
            Self::CompletedExternal => "completed-external",
        }
    }

    pub fn parse(raw: &str) -> crate::failures::Result<Self> {
        match raw {
            "committed-local" => Ok(Self::CommittedLocal),
            "pre-effect-pending" => Ok(Self::PreEffectPending),
            "completed-external" => Ok(Self::CompletedExternal),
            other => Err(crate::failures::Failure::invalid_harness(format!("unknown WAL intent state `{other}`"))),
        }
    }
}

/// Input specification for writing one durable WAL intent record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalIntentRecord {
    pub intent_id: String,
    pub domain: WalIntentDomain,
    pub state: WalIntentState,
    pub startup_receipt_ref: String,
    pub payload_ref: String,
    pub completion_receipt_ref: Option<String>,
}

/// Result of read-only WAL reconciliation over the state root under `classify-v2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalReconciliationOutcome {
    pub evidence_refs: Vec<String>,
    pub reconciled_intent_refs: Vec<String>,
    pub completed_external_refs: Vec<String>,
    pub uncertain_effects: Vec<super::super::records::crashes::UncertainExternalEffectProjection>,
}

/// Fail-closed WAL verification error mapping directly to `molten_playback::quarantine`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct WalQuarantineFailure {
    pub(in super::super) reason: molten_playback::quarantine::WalQuarantineReason,
    pub(in super::super) detail: String,
    pub(in super::super) failed_record_id: Option<String>,
}

/// Encodes one [`WalIntentRecord`] with its canonical BLAKE3 body checksum.
pub fn wal_intent_value(intent: &WalIntentRecord) -> crate::failures::Result<preserves::IOValue> {
    inspect::validate_intent_invariants(intent)?;
    let checksum = inspect::wal_intent_body_checksum(intent)?;
    Ok(crate::codec::record(WAL_INTENT_RECORD_LABEL, vec![
        crate::codec::string(super::super::vocabulary::settings::NODE_WAL_INTENT_SCHEMA_V1),
        crate::codec::record("intent-id", vec![crate::codec::string(&intent.intent_id)]),
        crate::codec::record("domain", vec![crate::codec::string(intent.domain.as_str())]),
        crate::codec::record("state", vec![crate::codec::string(intent.state.as_str())]),
        crate::codec::record("startup", vec![crate::codec::string(&intent.startup_receipt_ref)]),
        crate::codec::record("payload-ref", vec![crate::codec::string(&intent.payload_ref)]),
        crate::codec::record("completion-receipt-ref", vec![super::super::records::fields::optional_string(
            intent.completion_receipt_ref.as_deref(),
        )]),
        crate::codec::record("checksum", vec![crate::codec::string(&checksum)]),
    ]))
}

/// Atomically persists one checksummed WAL intent under `control/service/wal-intents/`.
pub fn write_wal_intent_with_root(
    root: &crate::node_state::DirectoryRoot,
    intent: &WalIntentRecord,
) -> crate::failures::Result<String> {
    let value = wal_intent_value(intent)?;
    let intent_ref = crate::codec::canonical_hash(&value)?;
    let path = super::super::store::paths::node_leaf_path(super::super::store::paths::NodeLeaf {
        base: super::super::vocabulary::settings::CONTROL_SERVICE_WAL_INTENTS_DIR,
        leaf: &format!("{}.wal-intent.preserves", intent.intent_id),
    })?;
    super::super::store::storage::publish_preserves(root, &path, &value)?;
    Ok(intent_ref)
}

/// Gathers and verifies every durable WAL intent and optional Redb WAL store strictly read-only.
pub(in super::super) fn reconcile_wal_intents_with_root(
    root: &crate::node_state::DirectoryRoot,
    expected_startup_ref: &str,
) -> std::result::Result<WalReconciliationOutcome, WalQuarantineFailure> {
    inspect::verify_optional_redb_wal(root)?;
    let Some((wal_scope, entries)) = inspect::list_wal_intent_entries(root)? else {
        return Ok(WalReconciliationOutcome::default());
    };
    let mut outcome = WalReconciliationOutcome::default();
    for entry in entries {
        inspect::apply_wal_intent_entry(&wal_scope, entry, expected_startup_ref, &mut outcome)?;
    }
    Ok(outcome)
}

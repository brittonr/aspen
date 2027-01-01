//! The registry's inputs, parsed values and receipts. Each parsed value keeps its canonical
//! `PackedValue` beside the fields read from it, and its ref is the BLAKE3 identity of that value.

mod entries {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftGroupManifestInput {
        pub group_id: String,
        pub members: Vec<String>,
        pub state_machine: String,
        pub command_schemas: Vec<String>,
        pub read_mode: String,
        pub snapshot_policy_ref: String,
        pub policy_refs: Vec<String>,
        pub resource_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftGroupManifest {
        pub manifest_ref: String,
        pub group_id: String,
        pub members: Vec<String>,
        pub state_machine: String,
        pub command_schemas: Vec<String>,
        pub read_mode: String,
        pub snapshot_policy_ref: String,
        pub policy_refs: Vec<String>,
        pub resource_refs: Vec<String>,
        pub algorithm_profile: String,
        pub admitted_profile_version: String,
        pub read_consistency_support: Vec<String>,
        pub quorum_rule: String,
        pub membership_policy_refs: Vec<String>,
        pub placement_ref: Option<String>,
        pub fault_model_caveats: Vec<String>,
        pub required_evidence_refs: Vec<String>,
        pub production_status: String,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryCommandInput {
        pub operation: String,
        pub namespace: String,
        pub name: String,
        pub target_ref: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryCommand {
        pub command_ref: String,
        pub operation: String,
        pub namespace: String,
        pub name: String,
        pub target_ref: Option<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftCommandEnvelopeInput {
        pub group_ref: String,
        pub client_session: String,
        pub sequence: u64,
        pub command: molten_preserves_core::model::PackedValue,
        pub authority_refs: Vec<String>,
        pub policy_refs: Vec<String>,
        pub resource_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftCommandEnvelope {
        pub envelope_ref: String,
        pub group_ref: String,
        pub client_session: String,
        pub sequence: u64,
        pub command: molten_preserves_core::model::PackedValue,
        pub authority_refs: Vec<String>,
        pub policy_refs: Vec<String>,
        pub resource_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryState {
        pub state_ref: String,
        pub entries: Vec<super::super::ControlRegistryEntry>,
        pub client_sessions: Vec<super::super::ClientSessionRecord>,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftPredicateReceipt {
        pub predicate_ref: String,
        pub predicate: String,
        pub decision: String,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftLogEntry {
        pub entry_ref: String,
        pub group_ref: String,
        pub term: u64,
        pub index: u64,
        pub prior_log_ref: Option<String>,
        pub command_ref: String,
        pub command: molten_preserves_core::model::PackedValue,
        pub append_predicate_ref: String,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftCommitReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub group_ref: String,
        pub term: u64,
        pub index: u64,
        pub command_ref: String,
        pub log_entry_ref: Option<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }
}

mod outcomes {
    use super::entries::*;
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub operation: String,
        pub command_ref: String,
        pub state_before_ref: String,
        pub state_after_ref: Option<String>,
        pub duplicate: bool,
        pub diagnostics: Vec<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryProposal {
        pub decision: String,
        pub duplicate: bool,
        pub envelope: RaftCommandEnvelope,
        pub predicates: Vec<RaftPredicateReceipt>,
        pub log_entry: Option<RaftLogEntry>,
        pub commit_receipt: RaftCommitReceipt,
        pub registry_receipt: ControlRegistryReceipt,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryTransition {
        pub proposal: ControlRegistryProposal,
        pub state_after: Option<ControlRegistryState>,
        pub next_committed_index: u64,
        pub next_last_log_ref: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryRuntime {
        pub manifest: RaftGroupManifest,
        pub term: u64,
        pub committed_index: u64,
        pub last_log_ref: Option<String>,
        pub state: ControlRegistryState,
        pub log_entries: Vec<RaftLogEntry>,
        pub commit_receipts: Vec<RaftCommitReceipt>,
        pub registry_receipts: Vec<ControlRegistryReceipt>,
        pub predicate_receipts: Vec<RaftPredicateReceipt>,
    }

    /// A read served from one in-process registry instance. The receipt binds that instance's
    /// committed state, term, index, and group manifest; callers cannot supply them separately.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ControlRegistryReadInput<'a> {
        pub runtime: &'a ControlRegistryRuntime,
        pub read_consistency_mode: String,
        pub namespace: String,
        pub name: String,
        pub authority_refs: Vec<String>,
        pub resource_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftReadReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub read_consistency_mode: String,
        pub target_ref: Option<String>,
        pub diagnostics: Vec<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftSnapshotInput {
        pub group_ref: String,
        pub term: u64,
        pub index: u64,
        pub state: molten_preserves_core::model::PackedValue,
        pub log_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftSnapshot {
        pub snapshot_ref: String,
        pub group_ref: String,
        pub term: u64,
        pub index: u64,
        pub state: ControlRegistryState,
        pub content_ref: String,
        pub value: molten_preserves_core::model::PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftRecoveryInput {
        pub group_ref: String,
        pub snapshot: molten_preserves_core::model::PackedValue,
        pub log_entries: Vec<molten_preserves_core::model::PackedValue>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RaftRecoveryReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub restored_state_ref: Option<String>,
        pub diagnostics: Vec<String>,
        pub value: molten_preserves_core::model::PackedValue,
    }
}

pub use self::entries::*;
pub use self::outcomes::*;

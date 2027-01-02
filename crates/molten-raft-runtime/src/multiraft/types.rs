//! Public configuration, authorization, wire-frame, receipt, and error types for
//! [`super::GroupClusterManager`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

/// Configuration for hosting one consensus group inside [`super::GroupClusterManager`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupConfig {
    pub routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    pub node_id: String,
    pub group_name: String,
    pub command_schema: String,
    pub initial_voters: std::collections::BTreeSet<String>,
    pub initial_learners: std::collections::BTreeSet<String>,
    pub min_safe_voters: u32,
    pub snapshot_threshold: usize,
    pub fencing_epoch: u64,
}

/// Explicit operator authorization required for dynamic membership reconfiguration proposals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconfigAuthorization {
    pub actor_id: String,
    pub capability_ref: String,
    pub authorized_group_id: molten_raft_core::multiraft::ConsensusGroupId,
}

impl ReconfigAuthorization {
    pub fn validate(&self, target_group: molten_raft_core::multiraft::ConsensusGroupId) -> Result<(), GroupHostError> {
        if self.actor_id.trim().is_empty() {
            return Err(GroupHostError::UnauthorizedReconfig {
                reason: "reconfiguration actor_id must be non-empty".to_owned(),
            });
        }
        let is_valid_ref = self.capability_ref.strip_prefix("blake3:").is_some_and(|hex| {
            hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        if !is_valid_ref {
            return Err(GroupHostError::UnauthorizedReconfig {
                reason: "reconfiguration capability_ref must be a valid blake3 digest".to_owned(),
            });
        }
        if self.authorized_group_id != target_group {
            return Err(GroupHostError::UnauthorizedReconfig {
                reason: format!(
                    "reconfiguration authorization bound to `{}` cannot modify `{target_group}`",
                    self.authorized_group_id
                ),
            });
        }
        debug_assert!(!self.actor_id.trim().is_empty());
        debug_assert_eq!(self.authorized_group_id, target_group);
        Ok(())
    }
}

/// Group-scoped peer frame binding `(group_id, profile_id, generation)` to a Raft envelope and
/// its content-addressed payloads / dynamic configuration metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedWireFrame {
    pub routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    pub envelope: molten_raft_core::model::ReplicaMessageEnvelope,
    pub command_payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub config_entries: Vec<molten_raft_core::reconfig::ConfigLogEntry>,
    pub snapshot_config: Option<molten_raft_core::reconfig::SnapshotConfigBoundary>,
    pub snapshot_bytes: Option<Vec<u8>>,
}

/// Receipt returned when a dynamic single-server (§4.1) reconfiguration is proposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupReconfigReceipt {
    pub group_id: molten_raft_core::multiraft::ConsensusGroupId,
    pub routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    pub log_index: u64,
    pub term: u64,
    pub config_epoch: u64,
    pub config_ref: String,
    pub voters: std::collections::BTreeSet<String>,
    pub learners: std::collections::BTreeSet<String>,
}

/// Step report emitted after advancing one Multi-Raft group and committing its Redb namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupStepReport {
    pub group_id: molten_raft_core::multiraft::ConsensusGroupId,
    pub routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    pub summary: molten_raft_core::multiraft::GroupSummary,
    pub outbound_frames: Vec<ScopedWireFrame>,
    pub effects: Vec<molten_raft_core::model::ReplicaEffect>,
}

/// Typed errors returned by the Multi-Raft shell and learner catch-up pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GroupHostError {
    Router(molten_raft_core::multiraft::GroupRouterError),
    Replica(molten_raft_core::denial::ReplicaError),
    Reconfig(molten_raft_core::reconfig::ReconfigError),
    Runtime(crate::member::NodeError),
    MixedProfileDenied {
        group_id: molten_raft_core::multiraft::ConsensusGroupId,
        expected: molten_raft_core::model::EngineProfile,
        actual: molten_raft_core::model::EngineProfile,
    },
    CrossGroupFrameDenied {
        expected_group: molten_raft_core::multiraft::ConsensusGroupId,
        expected_binding: String,
        actual_binding: String,
    },
    CrossGenerationDenied {
        group_id: molten_raft_core::multiraft::ConsensusGroupId,
        expected: u64,
        actual: u64,
    },
    StaticProfileForbidsDynamicOp {
        group_id: molten_raft_core::multiraft::ConsensusGroupId,
        profile: molten_raft_core::model::EngineProfile,
    },
    UnauthorizedReconfig {
        reason: String,
    },
    UnsupportedReadMode {
        mode: molten_raft_core::model::ReadMode,
        reason: String,
    },
    PayloadDigestMismatch {
        command_ref: String,
        actual_ref: String,
    },
    LearnerSnapshotDigestMismatch {
        expected: String,
        actual: String,
    },
    LearnerSnapshotBoundaryMismatch {
        reason: String,
    },
    LearnerSnapshotTooLarge {
        bytes: usize,
        max_bytes: usize,
    },
    LearnerNotCaughtUp {
        learner_id: String,
        match_index: u64,
        required_index: u64,
    },
    InvalidGroupConfig(String),
}

impl std::fmt::Display for GroupHostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Router(err) => write!(f, "multiraft router error: {err}"),
            Self::Replica(err) => write!(f, "multiraft replica error: {err}"),
            Self::Reconfig(err) => write!(f, "multiraft reconfig error: {err}"),
            Self::Runtime(err) => write!(f, "multiraft runtime error: {err}"),
            Self::MixedProfileDenied {
                group_id,
                expected,
                actual,
            } => write!(f, "substituted group binding for `{group_id}`: expected profile `{expected}`, got `{actual}`"),
            Self::CrossGroupFrameDenied {
                expected_group,
                expected_binding,
                actual_binding,
            } => write!(
                f,
                "cross-group frame denied for `{expected_group}`: expected binding `{expected_binding}`, got `{actual_binding}`"
            ),
            Self::CrossGenerationDenied {
                group_id,
                expected,
                actual,
            } => write!(f, "stale generation denied for `{group_id}`: expected {expected}, got {actual}"),
            Self::StaticProfileForbidsDynamicOp { group_id, profile } => {
                write!(f, "static profile `{profile}` on `{group_id}` forbids dynamic membership operations")
            }
            Self::UnauthorizedReconfig { reason } => write!(f, "unauthorized reconfiguration denied: {reason}"),
            Self::UnsupportedReadMode { mode, reason } => write!(f, "read mode {mode:?} denied: {reason}"),
            Self::PayloadDigestMismatch {
                command_ref,
                actual_ref,
            } => write!(f, "payload digest mismatch: expected `{command_ref}`, got `{actual_ref}`"),
            Self::LearnerSnapshotDigestMismatch { expected, actual } => {
                write!(f, "learner snapshot digest mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::LearnerSnapshotBoundaryMismatch { reason } => {
                write!(f, "learner snapshot boundary mismatch: {reason}")
            }
            Self::LearnerSnapshotTooLarge { bytes, max_bytes } => {
                write!(f, "learner snapshot {bytes} bytes exceeds maximum {max_bytes}")
            }
            Self::LearnerNotCaughtUp {
                learner_id,
                match_index,
                required_index,
            } => write!(
                f,
                "learner `{learner_id}` match_index {match_index} has not caught up to required index {required_index}"
            ),
            Self::InvalidGroupConfig(msg) => write!(f, "invalid multiraft group config: {msg}"),
        }
    }
}

impl std::error::Error for GroupHostError {}

impl From<molten_raft_core::multiraft::GroupRouterError> for GroupHostError {
    fn from(err: molten_raft_core::multiraft::GroupRouterError) -> Self {
        Self::Router(err)
    }
}

impl From<molten_raft_core::denial::ReplicaError> for GroupHostError {
    fn from(err: molten_raft_core::denial::ReplicaError) -> Self {
        Self::Replica(err)
    }
}

impl From<molten_raft_core::reconfig::ReconfigError> for GroupHostError {
    fn from(err: molten_raft_core::reconfig::ReconfigError) -> Self {
        Self::Reconfig(err)
    }
}

impl From<crate::member::NodeError> for GroupHostError {
    fn from(err: crate::member::NodeError) -> Self {
        Self::Runtime(err)
    }
}

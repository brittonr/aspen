//! Data model, error types, and fail-closed input validators for whole-cluster pre-canary replay.

const BLAKE3_HEX_LEN: usize = 64;

/// Fail-closed errors returned by the whole-cluster pre-canary replay gate.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum ClusterPreCanaryError {
    InvalidDigest {
        field: &'static str,
        value: String,
    },
    InvalidNodeId {
        node_id: String,
    },
    DuplicateNodeId {
        node_id: String,
    },
    InsufficientClusterNodes {
        required: usize,
        observed: usize,
    },
    ClusterLimitExceeded {
        count: usize,
        max: usize,
    },
    MissingNodeObservation {
        node_id: String,
    },
    UnexpectedNodeObservation {
        node_id: String,
    },
    NonMonotonicFabricTick {
        node_id: String,
        start_tick: u64,
        end_tick: u64,
    },
    EventCountMismatch {
        node_id: String,
        recorded: u64,
        replayed: u64,
    },
    ShadowRuntimeUnverified {
        node_id: String,
        runtime: &'static str,
    },
    NodeReplayDivergence {
        node_id: String,
        expected_state_hash: String,
        observed_state_hash: String,
    },
    SloViolation {
        node_id: String,
        metric: &'static str,
        observed: u64,
        threshold: u64,
    },
    ReportDigestMismatch {
        expected: String,
        actual: String,
    },
    UnsupportedSchema {
        schema_version: String,
    },
    LengthOverflow {
        field: &'static str,
    },
}

impl std::fmt::Display for ClusterPreCanaryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::InvalidNodeId { node_id } => {
                write!(f, "invalid cluster node_id '{node_id}'")
            }
            Self::DuplicateNodeId { node_id } => {
                write!(f, "duplicate cluster node_id '{node_id}'")
            }
            Self::InsufficientClusterNodes { required, observed } => {
                write!(f, "whole-cluster pre-canary replay requires at least {required} nodes, observed {observed}")
            }
            Self::ClusterLimitExceeded { count, max } => {
                write!(f, "cluster node count {count} exceeds maximum {max}")
            }
            Self::MissingNodeObservation { node_id } => {
                write!(f, "missing shadow replay observation for recorded node '{node_id}'")
            }
            Self::UnexpectedNodeObservation { node_id } => {
                write!(f, "unexpected shadow replay observation for unrecorded node '{node_id}'")
            }
            Self::NonMonotonicFabricTick {
                node_id,
                start_tick,
                end_tick,
            } => {
                write!(f, "node '{node_id}' fabric tick interval [{start_tick}, {end_tick}] is non-monotonic")
            }
            Self::EventCountMismatch {
                node_id,
                recorded,
                replayed,
            } => {
                write!(f, "node '{node_id}' replayed {replayed} events but recorded trace had {recorded}")
            }
            Self::ShadowRuntimeUnverified { node_id, runtime } => {
                write!(f, "node '{node_id}' failed shadow runtime verification for '{runtime}'")
            }
            Self::NodeReplayDivergence {
                node_id,
                expected_state_hash,
                observed_state_hash,
            } => {
                write!(
                    f,
                    "node '{node_id}' shadow replay state diverged: expected {expected_state_hash}, observed {observed_state_hash}"
                )
            }
            Self::SloViolation {
                node_id,
                metric,
                observed,
                threshold,
            } => {
                write!(f, "node '{node_id}' violated SLO '{metric}': observed {observed}, threshold {threshold}")
            }
            Self::ReportDigestMismatch { expected, actual } => {
                write!(f, "pre-canary replay report_digest mismatch: expected {expected}, actual {actual}")
            }
            Self::UnsupportedSchema { schema_version } => {
                write!(f, "unsupported pre-canary replay schema '{schema_version}'")
            }
            Self::LengthOverflow { field } => {
                write!(f, "pre-canary replay field '{field}' length exceeds u64::MAX")
            }
        }
    }
}

impl std::error::Error for ClusterPreCanaryError {}

/// Content-addressed specification of the shadow live-upgrade runtime under test.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ShadowRuntimeSpec {
    pub executable_extent_digest: String,
    pub spacewasm_module_digest: String,
    pub wasm_policy_digest: String,
    pub catalog_upgrade_digest: String,
}

impl ShadowRuntimeSpec {
    /// Validate all four shadow-runtime artifact BLAKE3 digests fail-closed.
    pub fn validate(&self) -> Result<(), ClusterPreCanaryError> {
        validate_hex_64("executable_extent_digest", &self.executable_extent_digest)?;
        validate_hex_64("spacewasm_module_digest", &self.spacewasm_module_digest)?;
        validate_hex_64("wasm_policy_digest", &self.wasm_policy_digest)?;
        validate_hex_64("catalog_upgrade_digest", &self.catalog_upgrade_digest)?;
        Ok(())
    }
}

/// SLO reliability thresholds enforced across every replayed node before `canary_rollout`.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ClusterSloThresholds {
    pub max_p99_latency_us: u64,
    pub max_error_rate_ppm: u64,
    pub min_availability_ppm: u64,
    pub max_linearizability_violations: u64,
}

impl Default for ClusterSloThresholds {
    fn default() -> Self {
        Self {
            max_p99_latency_us: 25_000,
            max_error_rate_ppm: 1_000,
            min_availability_ppm: 999_000,
            max_linearizability_violations: 0,
        }
    }
}

/// Recorded production/fleet trace slice for one cluster node anchored in `molten-fabric-time`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct RecordedNodeTrace {
    pub node_id: String,
    pub fabric_epoch: u64,
    pub start_tick: u64,
    pub end_tick: u64,
    pub event_count: u64,
    pub trace_digest: String,
    pub expected_shadow_state_hash: String,
}

/// Observed outcome of replaying one node's recorded trace against the shadow world.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ShadowNodeReplayObservation {
    pub node_id: String,
    pub observed_shadow_state_hash: String,
    pub replayed_events: u64,
    pub p99_latency_us: u64,
    pub error_rate_ppm: u64,
    pub availability_ppm: u64,
    pub linearizability_violations: u64,
    pub executable_extent_verified: bool,
    pub spacewasm_verified: bool,
}

/// Sealed whole-cluster pre-canary replay verdict passed to Kiln's `canary_rollout` gate.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ClusterPreCanaryReplayReport {
    pub schema_version: String,
    pub target_world_commit_digest: String,
    pub shadow_runtime: ShadowRuntimeSpec,
    pub node_ids: Vec<String>,
    pub node_count: usize,
    pub total_events_replayed: u64,
    pub worst_p99_latency_us: u64,
    pub worst_error_rate_ppm: u64,
    pub min_observed_availability_ppm: u64,
    pub linearizability_violations: u64,
    pub canary_rollout_admitted: bool,
    pub report_digest: String,
}

pub(super) fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ClusterPreCanaryError> {
    let is_valid = value.len() == BLAKE3_HEX_LEN
        && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if is_valid {
        Ok(())
    } else {
        Err(ClusterPreCanaryError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

pub(super) fn validate_node_id(node_id: &str) -> Result<(), ClusterPreCanaryError> {
    let has_invalid_len = node_id.is_empty() || node_id.len() > super::MAX_NODE_ID_BYTES;
    let is_trimmed_ascii = node_id.is_ascii() && node_id.trim() == node_id;
    let has_control = node_id.bytes().any(|b| b.is_ascii_control());
    if has_invalid_len || !is_trimmed_ascii || has_control {
        return Err(ClusterPreCanaryError::InvalidNodeId {
            node_id: node_id.to_string(),
        });
    }
    Ok(())
}

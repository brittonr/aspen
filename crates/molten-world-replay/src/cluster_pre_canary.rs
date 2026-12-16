//! Whole-cluster recorded-trace pre-canary replay gate (Wave 9).
//!
//! Pure functional core evaluating recorded 5-node cluster traces (`molten-fabric-time` +
//! `molten-distributed-multinode-core`) replayed against a shadow `molten-executable-extent` +
//! `molten-spacewasm` world and verifying `molten-reliability-model-core` SLO invariants prior to
//! Kiln `canary_rollout`.

use std::collections::BTreeMap;
use std::fmt;

/// Canonical schema version for whole-cluster pre-canary replay reports.
pub const CLUSTER_PRE_CANARY_SCHEMA_V1: &str = "aspen.cluster-pre-canary-replay.v1";

/// Domain-separation tag for canonical pre-canary replay report digests.
pub const CLUSTER_PRE_CANARY_DOMAIN_V1: &str = "aspen.cluster-pre-canary-replay.v1";

/// Minimum number of cluster nodes required for whole-cluster pre-canary trace replay.
pub const MIN_CANARY_CLUSTER_NODES: usize = 5;

/// Maximum number of cluster nodes admitted in one pre-canary replay gate evaluation.
pub const MAX_CLUSTER_NODES: usize = 64;

/// Maximum byte length of a node identifier.
pub const MAX_NODE_ID_BYTES: usize = 128;

const BLAKE3_HEX_LEN: usize = 64;

/// Fail-closed errors returned by the whole-cluster pre-canary replay gate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClusterPreCanaryError {
    InvalidDigest { field: &'static str, value: String },
    InvalidNodeId { node_id: String },
    DuplicateNodeId { node_id: String },
    InsufficientClusterNodes { required: usize, observed: usize },
    ClusterLimitExceeded { count: usize, max: usize },
    MissingNodeObservation { node_id: String },
    UnexpectedNodeObservation { node_id: String },
    NonMonotonicFabricTick { node_id: String, start_tick: u64, end_tick: u64 },
    EventCountMismatch { node_id: String, recorded: u64, replayed: u64 },
    ShadowRuntimeUnverified { node_id: String, runtime: &'static str },
    NodeReplayDivergence { node_id: String, expected_state_hash: String, observed_state_hash: String },
    SloViolation { node_id: String, metric: &'static str, observed: u64, threshold: u64 },
    ReportDigestMismatch { expected: String, actual: String },
    UnsupportedSchema { schema_version: String },
}

impl fmt::Display for ClusterPreCanaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
                write!(
                    f,
                    "whole-cluster pre-canary replay requires at least {required} nodes, observed {observed}"
                )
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
                write!(
                    f,
                    "node '{node_id}' fabric tick interval [{start_tick}, {end_tick}] is non-monotonic"
                )
            }
            Self::EventCountMismatch {
                node_id,
                recorded,
                replayed,
            } => {
                write!(
                    f,
                    "node '{node_id}' replayed {replayed} events but recorded trace had {recorded}"
                )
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
                write!(
                    f,
                    "node '{node_id}' violated SLO '{metric}': observed {observed}, threshold {threshold}"
                )
            }
            Self::ReportDigestMismatch { expected, actual } => {
                write!(f, "pre-canary replay report_digest mismatch: expected {expected}, actual {actual}")
            }
            Self::UnsupportedSchema { schema_version } => {
                write!(f, "unsupported pre-canary replay schema '{schema_version}'")
            }
        }
    }
}

impl std::error::Error for ClusterPreCanaryError {}

/// Content-addressed specification of the shadow live-upgrade runtime under test.
#[derive(Clone, Debug, Eq, PartialEq)]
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
#[derive(Clone, Debug, Eq, PartialEq)]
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
#[derive(Clone, Debug, Eq, PartialEq)]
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
#[derive(Clone, Debug, Eq, PartialEq)]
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

/// Evaluate recorded cluster traces against shadow `executable-extent` + `spacewasm` replay
/// observations and reliability SLO thresholds prior to Kiln `canary_rollout`.
///
/// Order-independent across `traces` and `observations` (canonicalized by `node_id`).
/// Fails closed if fewer than [`MIN_CANARY_CLUSTER_NODES`] (5) nodes were replayed, if any node
/// diverged, if `executable-extent` or `spacewasm` verification was not attested, or if any SLO
/// threshold was breached.
///
/// # Errors
/// Returns [`ClusterPreCanaryError`] on any validation, runtime, divergence, or SLO failure.
// r[impl aspen.w9.cluster_time_travel]
pub fn evaluate_cluster_pre_canary_replay(
    target_world_commit_digest: &str,
    shadow_runtime: &ShadowRuntimeSpec,
    slo: &ClusterSloThresholds,
    traces: &[RecordedNodeTrace],
    observations: &[ShadowNodeReplayObservation],
) -> Result<ClusterPreCanaryReplayReport, ClusterPreCanaryError> {
    validate_hex_64("target_world_commit_digest", target_world_commit_digest)?;
    shadow_runtime.validate()?;

    if traces.len() < MIN_CANARY_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::InsufficientClusterNodes {
            required: MIN_CANARY_CLUSTER_NODES,
            observed: traces.len(),
        });
    }
    if traces.len() > MAX_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::ClusterLimitExceeded {
            count: traces.len(),
            max: MAX_CLUSTER_NODES,
        });
    }
    if observations.len() > MAX_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::ClusterLimitExceeded {
            count: observations.len(),
            max: MAX_CLUSTER_NODES,
        });
    }

    let mut trace_map: BTreeMap<&str, &RecordedNodeTrace> = BTreeMap::new();
    for trace in traces {
        validate_node_id(&trace.node_id)?;
        validate_hex_64("trace_digest", &trace.trace_digest)?;
        validate_hex_64("expected_shadow_state_hash", &trace.expected_shadow_state_hash)?;
        if trace.end_tick < trace.start_tick {
            return Err(ClusterPreCanaryError::NonMonotonicFabricTick {
                node_id: trace.node_id.clone(),
                start_tick: trace.start_tick,
                end_tick: trace.end_tick,
            });
        }
        if trace_map.insert(trace.node_id.as_str(), trace).is_some() {
            return Err(ClusterPreCanaryError::DuplicateNodeId {
                node_id: trace.node_id.clone(),
            });
        }
    }

    let mut obs_map: BTreeMap<&str, &ShadowNodeReplayObservation> = BTreeMap::new();
    for obs in observations {
        validate_node_id(&obs.node_id)?;
        validate_hex_64("observed_shadow_state_hash", &obs.observed_shadow_state_hash)?;
        if obs_map.insert(obs.node_id.as_str(), obs).is_some() {
            return Err(ClusterPreCanaryError::DuplicateNodeId {
                node_id: obs.node_id.clone(),
            });
        }
        if !trace_map.contains_key(obs.node_id.as_str()) {
            return Err(ClusterPreCanaryError::UnexpectedNodeObservation {
                node_id: obs.node_id.clone(),
            });
        }
    }

    let mut node_ids = Vec::with_capacity(trace_map.len());
    let mut total_events_replayed = 0_u64;
    let mut worst_p99_latency_us = 0_u64;
    let mut worst_error_rate_ppm = 0_u64;
    let mut min_observed_availability_ppm = u64::MAX;
    let mut total_linearizability_violations = 0_u64;

    for (node_id, trace) in trace_map {
        let Some(obs) = obs_map.get(node_id) else {
            return Err(ClusterPreCanaryError::MissingNodeObservation {
                node_id: node_id.to_string(),
            });
        };
        if !obs.executable_extent_verified {
            return Err(ClusterPreCanaryError::ShadowRuntimeUnverified {
                node_id: node_id.to_string(),
                runtime: "molten-executable-extent",
            });
        }
        if !obs.spacewasm_verified {
            return Err(ClusterPreCanaryError::ShadowRuntimeUnverified {
                node_id: node_id.to_string(),
                runtime: "molten-spacewasm",
            });
        }
        if obs.replayed_events != trace.event_count {
            return Err(ClusterPreCanaryError::EventCountMismatch {
                node_id: node_id.to_string(),
                recorded: trace.event_count,
                replayed: obs.replayed_events,
            });
        }
        if obs.observed_shadow_state_hash != trace.expected_shadow_state_hash {
            return Err(ClusterPreCanaryError::NodeReplayDivergence {
                node_id: node_id.to_string(),
                expected_state_hash: trace.expected_shadow_state_hash.clone(),
                observed_state_hash: obs.observed_shadow_state_hash.clone(),
            });
        }
        if obs.p99_latency_us > slo.max_p99_latency_us {
            return Err(ClusterPreCanaryError::SloViolation {
                node_id: node_id.to_string(),
                metric: "p99_latency_us",
                observed: obs.p99_latency_us,
                threshold: slo.max_p99_latency_us,
            });
        }
        if obs.error_rate_ppm > slo.max_error_rate_ppm {
            return Err(ClusterPreCanaryError::SloViolation {
                node_id: node_id.to_string(),
                metric: "error_rate_ppm",
                observed: obs.error_rate_ppm,
                threshold: slo.max_error_rate_ppm,
            });
        }
        if obs.availability_ppm < slo.min_availability_ppm {
            return Err(ClusterPreCanaryError::SloViolation {
                node_id: node_id.to_string(),
                metric: "availability_ppm",
                observed: obs.availability_ppm,
                threshold: slo.min_availability_ppm,
            });
        }
        if obs.linearizability_violations > slo.max_linearizability_violations {
            return Err(ClusterPreCanaryError::SloViolation {
                node_id: node_id.to_string(),
                metric: "linearizability_violations",
                observed: obs.linearizability_violations,
                threshold: slo.max_linearizability_violations,
            });
        }

        node_ids.push(node_id.to_string());
        total_events_replayed = total_events_replayed.saturating_add(obs.replayed_events);
        worst_p99_latency_us = worst_p99_latency_us.max(obs.p99_latency_us);
        worst_error_rate_ppm = worst_error_rate_ppm.max(obs.error_rate_ppm);
        min_observed_availability_ppm = min_observed_availability_ppm.min(obs.availability_ppm);
        total_linearizability_violations =
            total_linearizability_violations.saturating_add(obs.linearizability_violations);
    }

    let node_count = node_ids.len();
    let mut report = ClusterPreCanaryReplayReport {
        schema_version: CLUSTER_PRE_CANARY_SCHEMA_V1.to_string(),
        target_world_commit_digest: target_world_commit_digest.to_string(),
        shadow_runtime: shadow_runtime.clone(),
        node_ids,
        node_count,
        total_events_replayed,
        worst_p99_latency_us,
        worst_error_rate_ppm,
        min_observed_availability_ppm,
        linearizability_violations: total_linearizability_violations,
        canary_rollout_admitted: true,
        report_digest: String::new(),
    };
    report.report_digest = compute_report_digest(&report);
    Ok(report)
}

/// Fail-closed verification of a [`ClusterPreCanaryReplayReport`].
///
/// # Errors
/// Returns [`ClusterPreCanaryError`] on schema drift, insufficient nodes, or digest tampering.
pub fn verify_cluster_pre_canary_report(
    report: &ClusterPreCanaryReplayReport,
) -> Result<(), ClusterPreCanaryError> {
    if report.schema_version != CLUSTER_PRE_CANARY_SCHEMA_V1 {
        return Err(ClusterPreCanaryError::UnsupportedSchema {
            schema_version: report.schema_version.clone(),
        });
    }
    validate_hex_64("target_world_commit_digest", &report.target_world_commit_digest)?;
    report.shadow_runtime.validate()?;
    validate_hex_64("report_digest", &report.report_digest)?;
    if report.node_count < MIN_CANARY_CLUSTER_NODES || report.node_ids.len() != report.node_count {
        return Err(ClusterPreCanaryError::InsufficientClusterNodes {
            required: MIN_CANARY_CLUSTER_NODES,
            observed: report.node_ids.len(),
        });
    }
    let recomputed = compute_report_digest(report);
    if report.report_digest != recomputed {
        return Err(ClusterPreCanaryError::ReportDigestMismatch {
            expected: report.report_digest.clone(),
            actual: recomputed,
        });
    }
    Ok(())
}

fn compute_report_digest(report: &ClusterPreCanaryReplayReport) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CLUSTER_PRE_CANARY_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema_version", report.schema_version.as_bytes());
    update_field(
        &mut hasher,
        "target_world_commit_digest",
        report.target_world_commit_digest.as_bytes(),
    );
    update_field(
        &mut hasher,
        "executable_extent_digest",
        report.shadow_runtime.executable_extent_digest.as_bytes(),
    );
    update_field(
        &mut hasher,
        "spacewasm_module_digest",
        report.shadow_runtime.spacewasm_module_digest.as_bytes(),
    );
    update_field(
        &mut hasher,
        "wasm_policy_digest",
        report.shadow_runtime.wasm_policy_digest.as_bytes(),
    );
    update_field(
        &mut hasher,
        "catalog_upgrade_digest",
        report.shadow_runtime.catalog_upgrade_digest.as_bytes(),
    );
    update_u64(&mut hasher, "node_count", u64::try_from(report.node_count).unwrap_or(u64::MAX));
    for node_id in &report.node_ids {
        update_field(&mut hasher, "node_id", node_id.as_bytes());
    }
    update_u64(&mut hasher, "total_events_replayed", report.total_events_replayed);
    update_u64(&mut hasher, "worst_p99_latency_us", report.worst_p99_latency_us);
    update_u64(&mut hasher, "worst_error_rate_ppm", report.worst_error_rate_ppm);
    update_u64(
        &mut hasher,
        "min_observed_availability_ppm",
        report.min_observed_availability_ppm,
    );
    update_u64(&mut hasher, "linearizability_violations", report.linearizability_violations);
    update_u64(&mut hasher, "canary_rollout_admitted", u64::from(report.canary_rollout_admitted));
    hasher.finalize().to_hex().to_string()
}

fn update_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    let label_len = u64::try_from(label.len()).unwrap_or(u64::MAX);
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = u64::try_from(value.len()).unwrap_or(u64::MAX);
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
}

fn update_u64(hasher: &mut blake3::Hasher, label: &str, value: u64) {
    update_field(hasher, label, &value.to_le_bytes());
}

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ClusterPreCanaryError> {
    let valid = value.len() == BLAKE3_HEX_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        Ok(())
    } else {
        Err(ClusterPreCanaryError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

fn validate_node_id(node_id: &str) -> Result<(), ClusterPreCanaryError> {
    if node_id.is_empty()
        || node_id.len() > MAX_NODE_ID_BYTES
        || !node_id.is_ascii()
        || node_id.trim() != node_id
        || node_id.bytes().any(|b| b.is_ascii_control())
    {
        return Err(ClusterPreCanaryError::InvalidNodeId {
            node_id: node_id.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_hash(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    fn shadow_runtime() -> ShadowRuntimeSpec {
        ShadowRuntimeSpec {
            executable_extent_digest: hex_hash("executable-extent-v2"),
            spacewasm_module_digest: hex_hash("spacewasm-module-v2"),
            wasm_policy_digest: hex_hash("wasm-policy-v2"),
            catalog_upgrade_digest: hex_hash("catalog-upgrade-v2"),
        }
    }

    fn five_node_cluster() -> (Vec<RecordedNodeTrace>, Vec<ShadowNodeReplayObservation>) {
        let nodes = ["aspen1", "aspen2", "aspen3", "aspen4", "aspen5"];
        let traces = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| RecordedNodeTrace {
                node_id: (*node).to_string(),
                fabric_epoch: 12,
                start_tick: 100,
                end_tick: 500 + (i as u64) * 10,
                event_count: 1_000 + (i as u64) * 50,
                trace_digest: hex_hash(&format!("trace-{node}")),
                expected_shadow_state_hash: hex_hash(&format!("shadow-state-{node}")),
            })
            .collect();

        let observations = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| ShadowNodeReplayObservation {
                node_id: (*node).to_string(),
                observed_shadow_state_hash: hex_hash(&format!("shadow-state-{node}")),
                replayed_events: 1_000 + (i as u64) * 50,
                p99_latency_us: 8_500 + (i as u64) * 400,
                error_rate_ppm: 100,
                availability_ppm: 999_800,
                linearizability_violations: 0,
                executable_extent_verified: true,
                spacewasm_verified: true,
            })
            .collect();

        (traces, observations)
    }

    // r[verify aspen.w9.cluster_time_travel]
    #[test]
    fn five_node_cluster_pre_canary_replay_passes_and_is_order_independent() {
        let commit_digest = hex_hash("world-commit-wave9-v2");
        let runtime = shadow_runtime();
        let slo = ClusterSloThresholds::default();
        let (traces, observations) = five_node_cluster();

        let report_a = evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces, &observations)
            .expect("5-node pre-canary replay must pass");
        verify_cluster_pre_canary_report(&report_a).expect("report verifies");

        assert!(report_a.canary_rollout_admitted);
        assert_eq!(report_a.node_count, 5);
        assert_eq!(report_a.total_events_replayed, 5_500);
        assert_eq!(report_a.linearizability_violations, 0);

        // Reversed input ordering produces bit-identical canonical report_digest.
        let mut traces_rev = traces;
        let mut obs_rev = observations;
        traces_rev.reverse();
        obs_rev.reverse();
        let report_b = evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces_rev, &obs_rev)
            .expect("reversed replay must pass");
        assert_eq!(report_a, report_b);
    }

    // r[verify aspen.w9.cluster_time_travel]
    #[test]
    fn pre_canary_gate_fails_closed_on_under_5_nodes_divergence_unverified_runtime_or_slo_breach() {
        let commit_digest = hex_hash("world-commit-wave9-v2");
        let runtime = shadow_runtime();
        let slo = ClusterSloThresholds::default();
        let (traces, observations) = five_node_cluster();

        // 1. Fewer than 5 nodes fails closed.
        assert!(matches!(
            evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces[..4], &observations[..4]),
            Err(ClusterPreCanaryError::InsufficientClusterNodes {
                required: 5,
                observed: 4
            })
        ));

        // 2. Shadow state divergence fails closed.
        let mut diverged = observations.clone();
        diverged[1].observed_shadow_state_hash = hex_hash("diverged-aspen2-state");
        assert!(matches!(
            evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces, &diverged),
            Err(ClusterPreCanaryError::NodeReplayDivergence { .. })
        ));

        // 3. Unverified executable-extent or spacewasm fails closed.
        let mut unverified_wasm = observations.clone();
        unverified_wasm[2].spacewasm_verified = false;
        assert!(matches!(
            evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces, &unverified_wasm),
            Err(ClusterPreCanaryError::ShadowRuntimeUnverified {
                runtime: "molten-spacewasm",
                ..
            })
        ));

        // 4. SLO latency or linearizability violation fails closed.
        let mut slo_breach = observations;
        slo_breach[3].linearizability_violations = 1;
        assert!(matches!(
            evaluate_cluster_pre_canary_replay(&commit_digest, &runtime, &slo, &traces, &slo_breach),
            Err(ClusterPreCanaryError::SloViolation {
                metric: "linearizability_violations",
                ..
            })
        ));
    }
}

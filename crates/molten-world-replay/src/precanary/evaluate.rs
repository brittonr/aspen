//! Pure evaluation, canonical digesting, and verification for whole-cluster pre-canary replay.

use std::collections::BTreeMap;

use super::CLUSTER_PRE_CANARY_SCHEMA_V1;
use super::ClusterPreCanaryError;
use super::ClusterPreCanaryReplayReport;
use super::ClusterSloThresholds;
use super::MAX_CLUSTER_NODES;
use super::MIN_CANARY_CLUSTER_NODES;
use super::RecordedNodeTrace;
use super::ShadowNodeReplayObservation;
use super::ShadowRuntimeSpec;
use super::digest::compute_report_digest;
use super::model::validate_hex_64;
use super::model::validate_node_id;

struct ReplayAggregate {
    node_ids: Vec<String>,
    total_events_replayed: u64,
    worst_p99_latency_us: u64,
    worst_error_rate_ppm: u64,
    min_observed_availability_ppm: u64,
    total_linearizability_violations: u64,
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
    validate_cluster_bounds(traces.len(), observations.len())?;

    let trace_map = index_traces(traces)?;
    let obs_map = index_observations(observations, &trace_map)?;
    let agg = aggregate_node_observations(&trace_map, &obs_map, slo)?;

    let node_count = agg.node_ids.len();
    let mut report = ClusterPreCanaryReplayReport {
        schema_version: CLUSTER_PRE_CANARY_SCHEMA_V1.to_string(),
        target_world_commit_digest: target_world_commit_digest.to_string(),
        shadow_runtime: shadow_runtime.clone(),
        node_ids: agg.node_ids,
        node_count,
        total_events_replayed: agg.total_events_replayed,
        worst_p99_latency_us: agg.worst_p99_latency_us,
        worst_error_rate_ppm: agg.worst_error_rate_ppm,
        min_observed_availability_ppm: agg.min_observed_availability_ppm,
        linearizability_violations: agg.total_linearizability_violations,
        canary_rollout_admitted: true,
        report_digest: String::new(),
    };
    report.report_digest = compute_report_digest(&report)?;
    Ok(report)
}

fn validate_cluster_bounds(trace_count: usize, observation_count: usize) -> Result<(), ClusterPreCanaryError> {
    if trace_count < MIN_CANARY_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::InsufficientClusterNodes {
            required: MIN_CANARY_CLUSTER_NODES,
            observed: trace_count,
        });
    }
    if trace_count > MAX_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::ClusterLimitExceeded {
            count: trace_count,
            max: MAX_CLUSTER_NODES,
        });
    }
    if observation_count > MAX_CLUSTER_NODES {
        return Err(ClusterPreCanaryError::ClusterLimitExceeded {
            count: observation_count,
            max: MAX_CLUSTER_NODES,
        });
    }
    Ok(())
}

fn index_traces(traces: &[RecordedNodeTrace]) -> Result<BTreeMap<&str, &RecordedNodeTrace>, ClusterPreCanaryError> {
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
    Ok(trace_map)
}

fn index_observations<'a>(
    observations: &'a [ShadowNodeReplayObservation],
    trace_map: &BTreeMap<&str, &RecordedNodeTrace>,
) -> Result<BTreeMap<&'a str, &'a ShadowNodeReplayObservation>, ClusterPreCanaryError> {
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
    Ok(obs_map)
}

fn aggregate_node_observations(
    trace_map: &BTreeMap<&str, &RecordedNodeTrace>,
    obs_map: &BTreeMap<&str, &ShadowNodeReplayObservation>,
    slo: &ClusterSloThresholds,
) -> Result<ReplayAggregate, ClusterPreCanaryError> {
    let mut agg = ReplayAggregate {
        node_ids: Vec::with_capacity(trace_map.len()),
        total_events_replayed: 0,
        worst_p99_latency_us: 0,
        worst_error_rate_ppm: 0,
        min_observed_availability_ppm: u64::MAX,
        total_linearizability_violations: 0,
    };
    for (&node_id, &trace) in trace_map {
        let Some(&obs) = obs_map.get(node_id) else {
            return Err(ClusterPreCanaryError::MissingNodeObservation {
                node_id: node_id.to_string(),
            });
        };
        verify_node_observation(node_id, trace, obs, slo)?;
        agg.node_ids.push(node_id.to_string());
        agg.total_events_replayed = agg.total_events_replayed.saturating_add(obs.replayed_events);
        agg.worst_p99_latency_us = agg.worst_p99_latency_us.max(obs.p99_latency_us);
        agg.worst_error_rate_ppm = agg.worst_error_rate_ppm.max(obs.error_rate_ppm);
        agg.min_observed_availability_ppm = agg.min_observed_availability_ppm.min(obs.availability_ppm);
        agg.total_linearizability_violations =
            agg.total_linearizability_violations.saturating_add(obs.linearizability_violations);
    }
    Ok(agg)
}

fn verify_node_observation(
    node_id: &str,
    trace: &RecordedNodeTrace,
    obs: &ShadowNodeReplayObservation,
    slo: &ClusterSloThresholds,
) -> Result<(), ClusterPreCanaryError> {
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
    verify_node_slo(node_id, obs, slo)
}

fn verify_node_slo(
    node_id: &str,
    obs: &ShadowNodeReplayObservation,
    slo: &ClusterSloThresholds,
) -> Result<(), ClusterPreCanaryError> {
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
    Ok(())
}

/// Fail-closed verification of a [`ClusterPreCanaryReplayReport`].
///
/// # Errors
/// Returns [`ClusterPreCanaryError`] on schema drift, insufficient nodes, or digest tampering.
pub fn verify_cluster_pre_canary_report(report: &ClusterPreCanaryReplayReport) -> Result<(), ClusterPreCanaryError> {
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
    let recomputed = compute_report_digest(report)?;
    if report.report_digest != recomputed {
        return Err(ClusterPreCanaryError::ReportDigestMismatch {
            expected: report.report_digest.clone(),
            actual: recomputed,
        });
    }
    Ok(())
}

//! Pure evaluation, canonical digesting, and verification for whole-cluster pre-canary replay.

use std::collections::BTreeMap;

use super::CLUSTER_PRE_CANARY_DOMAIN_V1;
use super::CLUSTER_PRE_CANARY_SCHEMA_V1;
use super::ClusterPreCanaryError;
use super::ClusterPreCanaryReplayReport;
use super::ClusterSloThresholds;
use super::MAX_CLUSTER_NODES;
use super::MIN_CANARY_CLUSTER_NODES;
use super::RecordedNodeTrace;
use super::ShadowNodeReplayObservation;
use super::ShadowRuntimeSpec;
use super::model::validate_hex_64;
use super::model::validate_node_id;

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
    report.report_digest = compute_report_digest(&report)?;
    Ok(report)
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

fn compute_report_digest(report: &ClusterPreCanaryReplayReport) -> Result<String, ClusterPreCanaryError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CLUSTER_PRE_CANARY_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema_version", report.schema_version.as_bytes())?;
    update_field(&mut hasher, "target_world_commit_digest", report.target_world_commit_digest.as_bytes())?;
    update_field(&mut hasher, "executable_extent_digest", report.shadow_runtime.executable_extent_digest.as_bytes())?;
    update_field(&mut hasher, "spacewasm_module_digest", report.shadow_runtime.spacewasm_module_digest.as_bytes())?;
    update_field(&mut hasher, "wasm_policy_digest", report.shadow_runtime.wasm_policy_digest.as_bytes())?;
    update_field(&mut hasher, "catalog_upgrade_digest", report.shadow_runtime.catalog_upgrade_digest.as_bytes())?;
    let node_count =
        u64::try_from(report.node_count).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: "node_count" })?;
    update_u64(&mut hasher, "node_count", node_count)?;
    for node_id in &report.node_ids {
        update_field(&mut hasher, "node_id", node_id.as_bytes())?;
    }
    update_u64(&mut hasher, "total_events_replayed", report.total_events_replayed)?;
    update_u64(&mut hasher, "worst_p99_latency_us", report.worst_p99_latency_us)?;
    update_u64(&mut hasher, "worst_error_rate_ppm", report.worst_error_rate_ppm)?;
    update_u64(&mut hasher, "min_observed_availability_ppm", report.min_observed_availability_ppm)?;
    update_u64(&mut hasher, "linearizability_violations", report.linearizability_violations)?;
    update_u64(&mut hasher, "canary_rollout_admitted", u64::from(report.canary_rollout_admitted))?;
    Ok(hasher.finalize().to_hex().to_string())
}

fn update_field(hasher: &mut blake3::Hasher, label: &'static str, value: &[u8]) -> Result<(), ClusterPreCanaryError> {
    let label_len = u64::try_from(label.len()).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: label })?;
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = u64::try_from(value.len()).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: label })?;
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
    Ok(())
}

fn update_u64(hasher: &mut blake3::Hasher, label: &'static str, value: u64) -> Result<(), ClusterPreCanaryError> {
    update_field(hasher, label, &value.to_le_bytes())
}

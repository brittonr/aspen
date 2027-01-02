//! Pure evaluation, canonical digesting, and verification for whole-cluster pre-canary replay.

struct PlaybackAggregate {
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
/// Returns [`ShadowCohortError`] on any validation, runtime, divergence, or SLO failure.
// r[impl aspen.w9.cluster_time_travel]
pub fn assess_shadow_cohort_playback(
    target_world_commit_digest: &str,
    shadow_runtime: &super::ShadowRuntimeSpec,
    slo: &super::CohortSloThresholds,
    traces: &[super::RecordedNodeTrace],
    observations: &[super::ShadowNodePlaybackObservation],
) -> Result<super::ShadowCohortPlaybackReport, super::ShadowCohortError> {
    super::model::validate_hex_64(super::model::HexField {
        field: "target_world_commit_digest",
        value: target_world_commit_digest,
    })?;
    shadow_runtime.validate()?;
    validate_cohort_bounds(CohortCounts {
        trace_count: traces.len(),
        observation_count: observations.len(),
    })?;

    let trace_map = index_traces(traces)?;
    let obs_map = index_observations(observations, &trace_map)?;
    let agg = aggregate_node_observations(&trace_map, &obs_map, slo)?;

    let node_count = agg.node_ids.len();
    let mut report = super::ShadowCohortPlaybackReport {
        schema_version: super::CLUSTER_PRE_CANARY_SCHEMA_V1.to_string(),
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
    report.report_digest = super::digest::compute_report_hash(&report)?;
    Ok(report)
}

struct CohortCounts {
    trace_count: usize,
    observation_count: usize,
}

fn validate_cohort_bounds(counts: CohortCounts) -> Result<(), super::ShadowCohortError> {
    if counts.trace_count < super::MIN_CANARY_CLUSTER_NODES {
        return Err(super::ShadowCohortError::InsufficientClusterNodes {
            required: super::MIN_CANARY_CLUSTER_NODES,
            observed: counts.trace_count,
        });
    }
    if counts.trace_count > super::MAX_CLUSTER_NODES {
        return Err(super::ShadowCohortError::ClusterLimitExceeded {
            count: counts.trace_count,
            max: super::MAX_CLUSTER_NODES,
        });
    }
    if counts.observation_count > super::MAX_CLUSTER_NODES {
        return Err(super::ShadowCohortError::ClusterLimitExceeded {
            count: counts.observation_count,
            max: super::MAX_CLUSTER_NODES,
        });
    }
    Ok(())
}

fn index_traces(
    traces: &[super::RecordedNodeTrace],
) -> Result<std::collections::BTreeMap<&str, &super::RecordedNodeTrace>, super::ShadowCohortError> {
    let mut trace_map: std::collections::BTreeMap<&str, &super::RecordedNodeTrace> = std::collections::BTreeMap::new();
    for trace in traces {
        super::model::validate_node_id(&trace.node_id)?;
        super::model::validate_hex_64(super::model::HexField {
            field: "trace_digest",
            value: &trace.trace_digest,
        })?;
        super::model::validate_hex_64(super::model::HexField {
            field: "expected_shadow_state_hash",
            value: &trace.expected_shadow_state_hash,
        })?;
        if trace.end_tick < trace.start_tick {
            return Err(super::ShadowCohortError::NonMonotonicFabricTick {
                node_id: trace.node_id.clone(),
                start_tick: trace.start_tick,
                end_tick: trace.end_tick,
            });
        }
        if trace_map.insert(trace.node_id.as_str(), trace).is_some() {
            return Err(super::ShadowCohortError::DuplicateNodeId {
                node_id: trace.node_id.clone(),
            });
        }
    }
    Ok(trace_map)
}

fn index_observations<'a>(
    observations: &'a [super::ShadowNodePlaybackObservation],
    trace_map: &std::collections::BTreeMap<&str, &super::RecordedNodeTrace>,
) -> Result<std::collections::BTreeMap<&'a str, &'a super::ShadowNodePlaybackObservation>, super::ShadowCohortError> {
    let mut obs_map: std::collections::BTreeMap<&str, &super::ShadowNodePlaybackObservation> =
        std::collections::BTreeMap::new();
    for obs in observations {
        super::model::validate_node_id(&obs.node_id)?;
        super::model::validate_hex_64(super::model::HexField {
            field: "observed_shadow_state_hash",
            value: &obs.observed_shadow_state_hash,
        })?;
        if obs_map.insert(obs.node_id.as_str(), obs).is_some() {
            return Err(super::ShadowCohortError::DuplicateNodeId {
                node_id: obs.node_id.clone(),
            });
        }
        if !trace_map.contains_key(obs.node_id.as_str()) {
            return Err(super::ShadowCohortError::UnexpectedNodeObservation {
                node_id: obs.node_id.clone(),
            });
        }
    }
    Ok(obs_map)
}

fn aggregate_node_observations(
    trace_map: &std::collections::BTreeMap<&str, &super::RecordedNodeTrace>,
    obs_map: &std::collections::BTreeMap<&str, &super::ShadowNodePlaybackObservation>,
    slo: &super::CohortSloThresholds,
) -> Result<PlaybackAggregate, super::ShadowCohortError> {
    let mut agg = PlaybackAggregate {
        node_ids: trace_map.keys().map(|node_id| (*node_id).to_string()).collect(),
        total_events_replayed: 0,
        worst_p99_latency_us: 0,
        worst_error_rate_ppm: 0,
        min_observed_availability_ppm: u64::MAX,
        total_linearizability_violations: 0,
    };
    for (&node_id, &trace) in trace_map {
        let Some(&obs) = obs_map.get(node_id) else {
            return Err(super::ShadowCohortError::MissingNodeObservation {
                node_id: node_id.to_string(),
            });
        };
        verify_node_observation(node_id, trace, obs, slo)?;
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
    trace: &super::RecordedNodeTrace,
    obs: &super::ShadowNodePlaybackObservation,
    slo: &super::CohortSloThresholds,
) -> Result<(), super::ShadowCohortError> {
    if !obs.executable_extent_verified {
        return Err(super::ShadowCohortError::ShadowRuntimeUnverified {
            node_id: node_id.to_string(),
            runtime: "molten-executable-extent",
        });
    }
    if !obs.spacewasm_verified {
        return Err(super::ShadowCohortError::ShadowRuntimeUnverified {
            node_id: node_id.to_string(),
            runtime: "molten-spacewasm",
        });
    }
    if obs.replayed_events != trace.event_count {
        return Err(super::ShadowCohortError::EventCountMismatch {
            node_id: node_id.to_string(),
            recorded: trace.event_count,
            replayed: obs.replayed_events,
        });
    }
    if obs.observed_shadow_state_hash != trace.expected_shadow_state_hash {
        return Err(super::ShadowCohortError::NodeReplayDivergence {
            node_id: node_id.to_string(),
            expected_state_hash: trace.expected_shadow_state_hash.clone(),
            observed_state_hash: obs.observed_shadow_state_hash.clone(),
        });
    }
    verify_node_slo(node_id, obs, slo)
}

fn verify_node_slo(
    node_id: &str,
    obs: &super::ShadowNodePlaybackObservation,
    slo: &super::CohortSloThresholds,
) -> Result<(), super::ShadowCohortError> {
    if obs.p99_latency_us > slo.max_p99_latency_us {
        return Err(super::ShadowCohortError::SloViolation {
            node_id: node_id.to_string(),
            metric: "p99_latency_us",
            observed: obs.p99_latency_us,
            threshold: slo.max_p99_latency_us,
        });
    }
    if obs.error_rate_ppm > slo.max_error_rate_ppm {
        return Err(super::ShadowCohortError::SloViolation {
            node_id: node_id.to_string(),
            metric: "error_rate_ppm",
            observed: obs.error_rate_ppm,
            threshold: slo.max_error_rate_ppm,
        });
    }
    if obs.availability_ppm < slo.min_availability_ppm {
        return Err(super::ShadowCohortError::SloViolation {
            node_id: node_id.to_string(),
            metric: "availability_ppm",
            observed: obs.availability_ppm,
            threshold: slo.min_availability_ppm,
        });
    }
    if obs.linearizability_violations > slo.max_linearizability_violations {
        return Err(super::ShadowCohortError::SloViolation {
            node_id: node_id.to_string(),
            metric: "linearizability_violations",
            observed: obs.linearizability_violations,
            threshold: slo.max_linearizability_violations,
        });
    }
    Ok(())
}

/// Fail-closed verification of a [`ShadowCohortPlaybackReport`].
///
/// # Errors
/// Returns [`ShadowCohortError`] on schema drift, insufficient nodes, or digest tampering.
pub fn verify_shadow_cohort_report(report: &super::ShadowCohortPlaybackReport) -> Result<(), super::ShadowCohortError> {
    if report.schema_version != super::CLUSTER_PRE_CANARY_SCHEMA_V1 {
        return Err(super::ShadowCohortError::UnsupportedSchema {
            schema_version: report.schema_version.clone(),
        });
    }
    super::model::validate_hex_64(super::model::HexField {
        field: "target_world_commit_digest",
        value: &report.target_world_commit_digest,
    })?;
    report.shadow_runtime.validate()?;
    super::model::validate_hex_64(super::model::HexField {
        field: "report_digest",
        value: &report.report_digest,
    })?;
    if report.node_count < super::MIN_CANARY_CLUSTER_NODES || report.node_ids.len() != report.node_count {
        return Err(super::ShadowCohortError::InsufficientClusterNodes {
            required: super::MIN_CANARY_CLUSTER_NODES,
            observed: report.node_ids.len(),
        });
    }
    let recomputed = super::digest::compute_report_hash(report)?;
    if report.report_digest != recomputed {
        return Err(super::ShadowCohortError::ReportDigestMismatch {
            expected: report.report_digest.clone(),
            actual: recomputed,
        });
    }
    Ok(())
}

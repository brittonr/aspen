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

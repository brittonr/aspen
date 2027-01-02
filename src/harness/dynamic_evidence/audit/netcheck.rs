//! `iroh-doctor`-inspired read-only network pre-flight diagnostic (`aspen verify net` /
//! `molten-harness verify-net`), cross-host Wasm actor failover judge (`caller A`, owner
//! `B -> C -> B`), and Lattice DAG promotion/failure-retention gate judge.

pub const PREFLIGHT_SCHEMA: &str = "molten.verify-net.preflight.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NatClass {
    NoneDirectLan,
    EndpointIndependent,
    AddressDependent,
    Symmetric,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DirectPathStatus {
    DirectUpgraded,
    RelayOnly,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPreflightInput {
    pub environment: String,
    pub relay_url: String,
    pub relay_reachable: bool,
    pub relay_rtt_ms: Option<u64>,
    pub nat_class: NatClass,
    pub direct_path_status: DirectPathStatus,
    pub observed_peer_rtt_max_ms: Option<u64>,
    pub declared_rtt_max_ms: u64,
}

/// Read-only advisory network pre-flight receipt. Explicitly records `advisory_only = true` and
/// `substitutes_for_placement_readback = false` so it is never mistaken for qualification proof.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPreflightReport {
    pub schema: String,
    pub environment: String,
    pub relay_url: String,
    pub relay_reachable: bool,
    pub nat_class: NatClass,
    pub direct_path_status: DirectPathStatus,
    pub rtt_within_bound: bool,
    pub ready_for_campaign: bool,
    pub advisory_only: bool,
    pub substitutes_for_placement_readback: bool,
    pub diagnostics: Vec<String>,
}

// r[impl molten.testing_harness.lattice_golden_multihost_workflow]
pub fn evaluate_network_preflight(input: &NetworkPreflightInput) -> NetworkPreflightReport {
    let mut diagnostics = Vec::new();
    if !input.relay_reachable {
        diagnostics.push(format!("self-hosted iroh-relay unreachable at {}", input.relay_url));
    }
    if input.direct_path_status != DirectPathStatus::DirectUpgraded {
        diagnostics.push("direct LAN/UDP path upgrade not observed".into());
    }
    let is_rtt_within_bound = input.observed_peer_rtt_max_ms.is_some_and(|rtt| rtt <= input.declared_rtt_max_ms);
    if !is_rtt_within_bound {
        diagnostics
            .push(format!("observed peer RTT missing or exceeds declared {}ms bound", input.declared_rtt_max_ms));
    }
    let is_ready_for_campaign =
        input.relay_reachable && input.direct_path_status == DirectPathStatus::DirectUpgraded && is_rtt_within_bound;
    debug_assert_eq!(is_ready_for_campaign, diagnostics.is_empty());
    debug_assert!(diagnostics.len() <= 3);
    NetworkPreflightReport {
        schema: PREFLIGHT_SCHEMA.into(),
        environment: input.environment.clone(),
        relay_url: input.relay_url.clone(),
        relay_reachable: input.relay_reachable,
        nat_class: input.nat_class,
        direct_path_status: input.direct_path_status,
        rtt_within_bound: is_rtt_within_bound,
        ready_for_campaign: is_ready_for_campaign,
        advisory_only: true,
        substitutes_for_placement_readback: false,
        diagnostics,
    }
}

/// Truthful cross-host Wasm actor failover observation (`caller A`, owner `B -> C -> B`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorFailoverRun {
    pub caller_host: String,
    pub initial_owner: String,
    pub failover_owner: String,
    pub returned_owner: String,
    pub committed_before_failover: u64,
    pub committed_during_failover: u64,
    pub committed_after_return: u64,
    pub duplicate_committed_effects: u64,
    pub stale_incarnation_commits_accepted: u64,
    pub unauthorized_dials_accepted: u64,
    pub uncertain_classified_honestly: bool,
    pub replay_complete_offline_verified: bool,
}

/// Enforces all four non-vacuous cross-host actor failover predicates (`B -> C -> B` progress,
/// exactly-once committed effects, stale-incarnation refusal, honest `Uncertain` + offline replay)
/// and denies zero-progress runs, stale-incarnation writes, and unauthorized cross-host dials.
// r[impl molten.addressable_actor.cross_host_wasm_failover_proof]
pub fn judge_actor_failover(run: &ActorFailoverRun) -> Result<(), super::super::bundle::DynamicIssue> {
    if run.unauthorized_dials_accepted > 0 {
        return Err(super::super::bundle::DynamicIssue::UnauthorizedDialDenied);
    }
    if run.stale_incarnation_commits_accepted > 0 {
        return Err(super::super::bundle::DynamicIssue::StaleIncarnationDenied);
    }
    let has_distinct_roles = !run.caller_host.is_empty()
        && !run.initial_owner.is_empty()
        && !run.failover_owner.is_empty()
        && run.caller_host != run.initial_owner
        && run.caller_host != run.failover_owner
        && run.initial_owner != run.failover_owner
        && run.returned_owner == run.initial_owner;
    let has_progress =
        run.committed_before_failover > 0 && run.committed_during_failover > 0 && run.committed_after_return > 0;
    if !has_distinct_roles || !has_progress {
        return Err(super::super::bundle::DynamicIssue::ZeroProgressActorDenied);
    }
    if run.duplicate_committed_effects > 0
        || !run.uncertain_classified_honestly
        || !run.replay_complete_offline_verified
    {
        return Err(super::super::bundle::DynamicIssue::ContentMalformed);
    }
    debug_assert_eq!(run.unauthorized_dials_accepted, 0);
    debug_assert_eq!(run.duplicate_committed_effects, 0);
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatticeStageOutcome {
    pub stage_id: String,
    pub passed: bool,
    pub diagnostic_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatticePromotionGateInput {
    pub stages: Vec<LatticeStageOutcome>,
    pub observed_soak_gap_ms: u64,
    pub max_soak_gap_ms: u64,
    pub provenance_mode: String,
    pub retained_raw_diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LatticePromotionVerdict {
    pub promoted: bool,
    pub denial: Option<String>,
    pub retained_raw_diagnostics: Vec<String>,
}

/// Evaluates the Lattice DAG promotion barrier: any failed stage, soak gap exceeding bound, or
/// cassette replay halts promotion fail-closed and retains all raw diagnostic artifacts intact.
// r[impl molten.testing_harness.lattice_golden_multihost_workflow]
pub fn evaluate_lattice_promotion_gate(
    input: &LatticePromotionGateInput,
) -> Result<LatticePromotionVerdict, (super::super::bundle::DynamicIssue, LatticePromotionVerdict)> {
    if input.provenance_mode == "cassette-replay" {
        let verdict = LatticePromotionVerdict {
            promoted: false,
            denial: Some(super::super::bundle::DynamicIssue::CassetteReplayDenied.as_str().into()),
            retained_raw_diagnostics: input.retained_raw_diagnostics.clone(),
        };
        return Err((super::super::bundle::DynamicIssue::CassetteReplayDenied, verdict));
    }
    let has_stage_failed = input.stages.is_empty() || input.stages.iter().any(|stage| !stage.passed);
    let is_soak_gap_exceeded = input.observed_soak_gap_ms > input.max_soak_gap_ms;
    if has_stage_failed || is_soak_gap_exceeded {
        let verdict = LatticePromotionVerdict {
            promoted: false,
            denial: Some(super::super::bundle::DynamicIssue::SoakGapOrFailure.as_str().into()),
            retained_raw_diagnostics: input.retained_raw_diagnostics.clone(),
        };
        return Err((super::super::bundle::DynamicIssue::SoakGapOrFailure, verdict));
    }
    debug_assert!(!input.stages.is_empty());
    debug_assert!(input.observed_soak_gap_ms <= input.max_soak_gap_ms);
    Ok(LatticePromotionVerdict {
        promoted: true,
        denial: None,
        retained_raw_diagnostics: input.retained_raw_diagnostics.clone(),
    })
}

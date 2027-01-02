//! Recovery evidence: each node's readiness observation split into the independently admitted
//! expectation (its post-recovery admission) and the verifier's output, and one row per endpoint
//! from the last attempt of each of the plan's final reads and the rail's post-recovery
//! `stable-membership`/`ready` samples. Rows report what the history shows; the importer judges
//! them.

const NS_PER_MS: u64 = 1_000_000;

type ExpectedMap = std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ExpectedReadiness>;
type ObservedMap = std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ReadinessEvidence>;

/// `readiness/<node>.json` (`molten.live-readiness-observation.v2`).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    schema: String,
    node: String,
    node_id: String,
    endpoint: String,
    /// The admission recorded at setup, before any probe.
    setup_admission: Admission,
    /// The admission readiness verified against after recovery.
    admission: Admission,
    challenge: crate::live_reliability::authority::Challenge,
    verified: crate::live_reliability::evidenceproof::ReadinessEvidence,
}

/// A grant-derived readiness admission.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Admission {
    probe_public_key: String,
    state: crate::live_reliability::authority::ProbeState,
}

/// Both readiness maps keyed by public endpoint, one per admitted node, covering exactly
/// `endpoints`. Only the member the operator-selected `fault` restarts with a new boot may carry a
/// fresh grant after recovery.
pub(super) fn readiness(
    documents: &std::collections::BTreeMap<String, Vec<u8>>,
    targets: &super::rail::Targets,
    endpoints: &std::collections::BTreeSet<String>,
    fault: &crate::live_reliability::fault::Mechanism,
) -> Result<(ExpectedMap, ObservedMap), super::Issue> {
    let nodes: std::collections::BTreeSet<&str> =
        targets.targets.iter().map(|target| target.facts.node_id.as_str()).collect();
    if nodes.len() != targets.targets.len() || !documents.keys().map(String::as_str).eq(nodes.iter().copied()) {
        return Err(super::Issue::Readiness);
    }
    let restarted = restarted_node(fault, targets);
    let observations = documents
        .iter()
        .map(|(node, bytes)| observation(node, bytes, targets, restarted == Some(node.as_str())))
        .collect::<Result<Vec<_>, _>>()?;
    let expected: ExpectedMap = observations
        .iter()
        .map(|observation| {
            (observation.endpoint.clone(), crate::live_reliability::evidenceproof::ExpectedReadiness {
                probe_public_key: observation.admission.probe_public_key.clone(),
                challenge: observation.challenge.clone(),
                state: observation.admission.state.clone(),
                // Campaigns run in denial mode: evidence precedes the approval it supports.
                production: None,
            })
        })
        .collect();
    if expected.len() != observations.len() || !expected.keys().eq(endpoints.iter()) {
        return Err(super::Issue::Readiness);
    }
    let observed: ObservedMap =
        observations.into_iter().map(|observation| (observation.endpoint, observation.verified)).collect();
    debug_assert_eq!(expected.len(), endpoints.len());
    debug_assert_eq!(observed.len(), expected.len());
    Ok((expected, observed))
}

/// The node a VM reboot or VM power loss restarts with a new boot, whose authority unit issues a
/// fresh grant at boot; `None` for every other fault.
fn restarted_node<'a>(
    fault: &crate::live_reliability::fault::Mechanism,
    targets: &'a super::rail::Targets,
) -> Option<&'a str> {
    let (crate::live_reliability::fault::Mechanism::VmReboot { endpoint, .. }
    | crate::live_reliability::fault::Mechanism::VmPowerLoss { endpoint, .. }) = fault
    else {
        return None;
    };
    targets.serving(endpoint).map(|target| target.facts.node_id.as_str())
}

fn observation(
    node: &str,
    bytes: &[u8],
    targets: &super::rail::Targets,
    is_restarted: bool,
) -> Result<Observation, super::Issue> {
    let observation: Observation = super::parse(bytes)?;
    let served = targets.node(node).map(|target| &target.endpoints);
    let is_target_mismatch = observation.schema != "molten.live-readiness-observation.v2"
        || observation.node != node
        || !served.is_some_and(|served| served.contains(&observation.endpoint));
    let is_challenge_mismatch =
        observation.challenge.endpoint != observation.endpoint || observation.challenge.node_id != observation.node_id;
    let is_verified_mismatch =
        observation.verified.node_id != observation.node_id || observation.verified.endpoint != observation.endpoint;
    if is_target_mismatch || is_challenge_mismatch || is_verified_mismatch {
        return Err(super::Issue::Readiness);
    }
    require_bounded_change(&observation.setup_admission, &observation.admission, is_restarted)?;
    Ok(observation)
}

/// The post-recovery admission keeps the setup's probe key, group, membership, generation,
/// transport session and readiness. Only a member a boot-cycle fault restarted may carry a fresh
/// grant and the bootstrap bound to it: its authority unit issues both at every boot, and nothing
/// else in the admission changes between lowerings of one cohort.
// r[impl molten.testing.live_cohort_boot_cycle_readiness]
fn require_bounded_change(setup: &Admission, admission: &Admission, is_restarted: bool) -> Result<(), super::Issue> {
    let mut reissued = setup.state.clone();
    reissued.grant_ref.clone_from(&admission.state.grant_ref);
    reissued.bootstrap_ref.clone_from(&admission.state.bootstrap_ref);
    let is_fixed = setup.probe_public_key == admission.probe_public_key && reissued == admission.state;
    if !is_fixed || (!is_restarted && setup.state != admission.state) {
        return Err(super::Issue::Recovery);
    }
    Ok(())
}

/// One row per final read; `recovered` is the fault's recovery event, `None` for a no-fault
/// campaign, whose readiness window starts at the first event.
pub(super) fn final_reads(
    admitted: &crate::live_reliability::profile::Admitted,
    plan: &crate::live_reliability::generator::OperationPlan,
    events: &[serde_json::Value],
    recovered: Option<u64>,
) -> Result<Vec<crate::live_reliability::evidence::FinalRead>, super::Issue> {
    let profile = admitted.profile();
    let final_start = plan.operations.len().checked_sub(profile.endpoints.len()).ok_or(super::Issue::Plan)?;
    plan.operations[final_start..]
        .iter()
        .map(|operation| final_read(profile, operation, events, recovered))
        .collect()
}

fn final_read(
    profile: &crate::live_reliability::profile::Register,
    operation: &crate::live_reliability::generator::PlannedOperation,
    events: &[serde_json::Value],
    recovered: Option<u64>,
) -> Result<crate::live_reliability::evidence::FinalRead, super::Issue> {
    let window_start = recovered.map_or(0, |recovered| recovered.saturating_add(1));
    // Retries bind each attempt to the one before it; the row reports the operation's last attempt.
    // r[impl molten.testing.live_cohort_bounded_retries]
    let (invoke_index, invoke) = indexed(events)
        .filter(|(_, event)| event["kind"] == "invoke" && event["logical_operation_id"] == operation.id)
        .last()
        .ok_or(super::Issue::FinalRead)?;
    let attempt_id = invoke["attempt_id"].as_str().ok_or(super::Issue::FinalRead)?;
    let (_, complete) = indexed(events)
        .find(|(_, event)| event["kind"] == "complete" && event["attempt_id"] == attempt_id)
        .ok_or(super::Issue::FinalRead)?;
    if complete["outcome"] != "ok" || complete["output"].is_null() {
        return Err(super::Issue::FinalRead);
    }
    let window = |phase: &'static str| {
        indexed(events).filter(move |(index, event)| {
            (window_start..invoke_index).contains(index) && event["kind"] == "lifecycle" && event["phase"] == phase
        })
    };
    let (ready_event, ready) = window("ready").last().ok_or(super::Issue::FinalRead)?;
    let (stable_membership_event, _) = window("stable-membership").last().ok_or(super::Issue::FinalRead)?;
    let observations = window("stable-membership").count();
    let stable_membership_observations = u32::try_from(observations).map_err(|_| super::Issue::FinalRead)?;
    let elapsed_ns = complete["controller_time_ns"]
        .as_u64()
        .zip(ready["controller_time_ns"].as_u64())
        .and_then(|(completed, ready)| completed.checked_sub(ready))
        .ok_or(super::Issue::FinalRead)?;
    debug_assert!(ready_event < invoke_index);
    debug_assert!(stable_membership_event < invoke_index);
    Ok(crate::live_reliability::evidence::FinalRead {
        endpoint: operation.endpoint.clone(),
        attempt_id: attempt_id.to_owned(),
        value: complete["output"].clone(),
        ready: true,
        ready_event,
        stable_membership_event,
        stable_membership_observations,
        stable_membership: stable_membership_observations >= profile.recovery.stable_membership_observations,
        elapsed_ms: elapsed_ns / NS_PER_MS,
    })
}

/// Events with their position, which is the index every importer reference uses.
fn indexed(events: &[serde_json::Value]) -> impl Iterator<Item = (u64, &serde_json::Value)> + Clone {
    (0_u64..).zip(events)
}

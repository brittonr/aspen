//! Recovery evidence: each node's readiness observation split into the independently admitted
//! expectation and the verifier's output, and one row per endpoint from the plan's final reads and
//! the rail's post-recovery `stable-membership`/`ready` samples. Rows report what the history
//! shows; the importer judges them.

const NS_PER_MS: u64 = 1_000_000;

type ExpectedMap = std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ExpectedReadiness>;
type ObservedMap = std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ReadinessEvidence>;

/// `readiness/<node>.json` (`molten.live-readiness-observation.v1`).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    schema: String,
    node: String,
    node_id: String,
    endpoint: String,
    admission: Admission,
    challenge: crate::live_reliability::authority::Challenge,
    verified: crate::live_reliability::evidenceproof::ReadinessEvidence,
}

/// The grant-derived admission recorded before any probe.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Admission {
    probe_public_key: String,
    state: crate::live_reliability::authority::ProbeState,
}

/// Both readiness maps keyed by public endpoint, one per admitted node, covering exactly
/// `endpoints`.
pub(super) fn readiness(
    documents: &std::collections::BTreeMap<String, Vec<u8>>,
    targets: &super::rail::Targets,
    endpoints: &std::collections::BTreeSet<String>,
) -> Result<(ExpectedMap, ObservedMap), super::Issue> {
    let nodes: std::collections::BTreeSet<&str> =
        targets.targets.iter().map(|target| target.facts.node_id.as_str()).collect();
    if nodes.len() != targets.targets.len() || !documents.keys().map(String::as_str).eq(nodes.iter().copied()) {
        return Err(super::Issue::Readiness);
    }
    let observations = documents
        .iter()
        .map(|(node, bytes)| observation(node, bytes, targets))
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
    let observed = observations.into_iter().map(|observation| (observation.endpoint, observation.verified)).collect();
    Ok((expected, observed))
}

fn observation(node: &str, bytes: &[u8], targets: &super::rail::Targets) -> Result<Observation, super::Issue> {
    let observation: Observation = super::parse(bytes)?;
    let served = targets.node(node).map(|target| &target.endpoints);
    if observation.schema != "molten.live-readiness-observation.v1"
        || observation.node != node
        || !served.is_some_and(|served| served.contains(&observation.endpoint))
        || observation.challenge.endpoint != observation.endpoint
        || observation.challenge.node_id != observation.node_id
        || observation.verified.node_id != observation.node_id
        || observation.verified.endpoint != observation.endpoint
    {
        return Err(super::Issue::Readiness);
    }
    Ok(observation)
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
    let (invoke_index, invoke) = indexed(events)
        .find(|(_, event)| event["kind"] == "invoke" && event["logical_operation_id"] == operation.id)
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

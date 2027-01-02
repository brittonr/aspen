use molten_core::dag_sync::*;

use super::*;

pub struct GraphTransferPorts<'a, A, R, T, C, P, O, E> {
    pub authority: &'a mut A,
    pub resources: &'a mut R,
    pub transport: &'a mut T,
    pub content: &'a mut C,
    pub progress: &'a mut P,
    pub observations: &'a mut O,
    pub receipts: &'a mut E,
}

#[derive(Debug, Clone)]
pub struct GraphTransferOutcome {
    pub plan: GraphPullPlan,
    pub progress: GraphPullProgress,
    pub receipt: GraphPullReceipt,
    pub authority_ref: String,
    pub resource_ref: String,
    pub evidence_refs: Vec<String>,
    pub canonical_receipt: CanonicalGraphEntry,
}

// r[impl molten.dag_sync.receiver_driven]
// r[impl molten.dag_sync.content_adapter_boundary]
// r[impl molten.dag_sync.resume_fencing]
pub fn run_graph_transfer<A, R, T, C, P, O, E>(
    graph: &PullGraph,
    mut request: GraphPullRequest,
    mut ports: GraphTransferPorts<'_, A, R, T, C, P, O, E>,
) -> molten_node_host::error::Result<GraphTransferOutcome>
where
    A: DagAuthorityPort,
    R: DagResourcePort,
    T: DagTransportPort,
    C: DagContentVerificationPort,
    P: DagProgressPort,
    O: DagObservationPort,
    E: DagReceiptPort,
{
    let loaded = ports.progress.load(&request.epoch_ref)?;
    if request.progress.is_some() && loaded.is_some() && request.progress != loaded {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "DAG-sync caller progress differs from durable progress",
        ));
    }
    if request.progress.is_none() {
        request.progress = loaded;
    }
    let result = plan_graph_pull(graph, &request);
    let plan = result.plan.ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness(format!("DAG-sync planning denied: {:?}", result.issues))
    })?;
    let authority = ports.authority.observe_authority(&plan)?;
    validate_authority(&authority, &plan)?;
    let resources = ports.resources.reserve(&plan)?;
    validate_resources(&resources, &plan)?;
    let mut progress = request.progress.unwrap_or_else(|| initial_progress(&plan, &request.policy_ref));
    let mut terminal_issue = None;
    let mut evidence_refs = vec![authority.authority_ref.clone(), resources.reservation_ref.clone()];

    for fetch in &plan.requests {
        if progress.verified.contains(&fetch.object_ref) {
            continue;
        }
        let step_ctx = FetchContext {
            plan: &plan,
            fetch,
            reservation_ref: &resources.reservation_ref,
            progress: &progress,
        };
        let (step_outcome, step_evidence) = execute_fetch_step(&step_ctx, &mut ports)?;
        evidence_refs.extend(step_evidence);
        match step_outcome {
            FetchStepOutcome::Verified(next) => progress = next,
            FetchStepOutcome::Stopped(issue) => {
                terminal_issue = Some(issue);
                break;
            }
        }
    }

    let receipt = transfer_receipt(&plan, &progress, terminal_issue);
    let canonical_receipt = canonical_graph_receipt(&receipt)?;
    ports.receipts.publish_receipt(&canonical_receipt)?;
    evidence_refs.push(canonical_receipt.record_ref.clone());
    evidence_refs.sort();
    evidence_refs.dedup();
    debug_assert!(!evidence_refs.is_empty());
    debug_assert!(!canonical_receipt.record_ref.is_empty());
    Ok(GraphTransferOutcome {
        plan,
        progress,
        receipt,
        authority_ref: authority.authority_ref,
        resource_ref: resources.reservation_ref,
        evidence_refs,
        canonical_receipt,
    })
}

struct FetchContext<'a> {
    plan: &'a GraphPullPlan,
    fetch: &'a GraphFetchRequest,
    reservation_ref: &'a str,
    progress: &'a GraphPullProgress,
}

#[octet::sealed_enum]
enum FetchStepOutcome {
    Verified(GraphPullProgress),
    Stopped(GraphPullError),
}

fn execute_fetch_step<A, R, T, C, P, O, E>(
    ctx: &FetchContext<'_>,
    ports: &mut GraphTransferPorts<'_, A, R, T, C, P, O, E>,
) -> molten_node_host::error::Result<(FetchStepOutcome, Vec<String>)>
where
    A: DagAuthorityPort,
    R: DagResourcePort,
    T: DagTransportPort,
    C: DagContentVerificationPort,
    P: DagProgressPort,
    O: DagObservationPort,
    E: DagReceiptPort,
{
    let mut step_evidence = Vec::with_capacity(5);
    // Authority and the reservation are re-admitted before every object fetch, so a revocation or
    // released reservation observed mid-transfer stops the next request.
    // r[impl molten.runtime_spine.admission_and_capability_hardening]
    let current_authority = ports.authority.observe_authority(ctx.plan)?;
    validate_authority(&current_authority, ctx.plan)?;
    let current_resources = ports.resources.confirm(ctx.plan, ctx.reservation_ref)?;
    validate_resources(&current_resources, ctx.plan)?;
    if current_resources.reservation_ref != ctx.reservation_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "DAG resource reservation changed during transfer",
        ));
    }
    step_evidence.push(current_authority.authority_ref.clone());
    let envelope = match received_envelope(ports.transport.request(ctx.fetch)?)? {
        Ok(envelope) => envelope,
        Err(issue) => return Ok((FetchStepOutcome::Stopped(issue), step_evidence)),
    };
    validate_envelope(&envelope, ctx.fetch)?;
    step_evidence.push(envelope.transport_observation_ref.clone());
    let response = ports.content.verify(ctx.plan, &envelope, &current_authority.authority_ref)?;
    let next = admit_graph_response(ctx.plan, ctx.progress, &response).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("DAG response denied: {issue:?}"))
    })?;
    let canonical_response = canonical_graph_response(&response)?;
    ports.observations.publish_response(&canonical_response)?;
    step_evidence.push(canonical_response.record_ref);
    let durable_ref = ports.progress.store(&next)?;
    validate_ref(&durable_ref, molten_preserves_shell::FieldLabel("DAG durable progress"))?;
    step_evidence.push(durable_ref);
    let canonical_progress = canonical_graph_progress(&next)?;
    ports.observations.publish_progress(&canonical_progress)?;
    step_evidence.push(canonical_progress.record_ref);
    debug_assert_eq!(step_evidence.len(), 5);
    debug_assert!(next.verified.len() >= ctx.progress.verified.len());
    Ok((FetchStepOutcome::Verified(next), step_evidence))
}

fn initial_progress(plan: &GraphPullPlan, policy_ref: &DagPolicyRef) -> GraphPullProgress {
    GraphPullProgress {
        epoch_ref: plan.epoch_ref.clone(),
        generation: plan.generation,
        strategy: plan.strategy,
        policy_ref: policy_ref.clone(),
        root_refs: plan.roots.clone(),
        schema_refs: plan.schema_refs.clone(),
        peers: plan.peers.clone(),
        verified: Vec::new(),
        steps_completed: 0,
    }
}

/// The received envelope, or the terminal issue for a validated deferral or cancellation.
fn received_envelope(
    outcome: TransferOutcome,
) -> molten_node_host::error::Result<std::result::Result<TransportEnvelope, GraphPullError>> {
    match outcome {
        TransferOutcome::Received(envelope) => Ok(Ok(envelope)),
        TransferOutcome::Deferred(observation_ref) => {
            validate_ref(&observation_ref, molten_preserves_shell::FieldLabel("DAG transfer deferral"))?;
            Ok(Err(GraphPullError::TransferDeferred))
        }
        TransferOutcome::Cancelled(observation_ref) => {
            validate_ref(&observation_ref, molten_preserves_shell::FieldLabel("DAG transfer cancellation"))?;
            Ok(Err(GraphPullError::TransferCancelled))
        }
    }
}

/// A complete receipt when every missing object was verified, and a partial one otherwise.
fn transfer_receipt(
    plan: &GraphPullPlan,
    progress: &GraphPullProgress,
    terminal_issue: Option<GraphPullError>,
) -> GraphPullReceipt {
    let missing = plan
        .missing
        .iter()
        .filter(|object| !progress.verified.contains(object))
        .cloned()
        .collect::<Vec<_>>();
    let decision = if missing.is_empty() {
        GraphPullDecision::Complete
    } else {
        GraphPullDecision::Partial
    };
    debug_assert_eq!(decision == GraphPullDecision::Complete, missing.is_empty());
    debug_assert!(missing.len() <= plan.missing.len());
    GraphPullReceipt {
        decision,
        plan_ref: Some(plan.plan_ref.clone()),
        epoch_ref: plan.epoch_ref.clone(),
        generation: plan.generation,
        strategy: plan.strategy,
        requested: plan.requests.len(),
        verified: progress.verified.len(),
        missing,
        issues: terminal_issue.into_iter().collect::<Vec<_>>(),
        non_claims: DAG_SYNC_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    }
}

fn validate_authority(observation: &AuthorityObservation, plan: &GraphPullPlan) -> molten_node_host::error::Result<()> {
    validate_ref(&observation.authority_ref, molten_preserves_shell::FieldLabel("DAG authority observation"))?;
    let is_plan_matched = observation.plan_ref == plan.plan_ref
        && observation.epoch_ref == plan.epoch_ref
        && observation.generation == plan.generation;
    if !observation.admitted || !is_plan_matched {
        return Err(molten_node_host::error::Failure::invalid_harness("DAG authority observation denied or drifted"));
    }
    Ok(())
}

fn validate_resources(observation: &ResourceObservation, plan: &GraphPullPlan) -> molten_node_host::error::Result<()> {
    validate_ref(&observation.reservation_ref, molten_preserves_shell::FieldLabel("DAG resource reservation"))?;
    if !observation.admitted || observation.plan_ref != plan.plan_ref {
        return Err(molten_node_host::error::Failure::invalid_harness("DAG resource reservation denied or drifted"));
    }
    Ok(())
}

// r[impl molten.dag_sync.receiver_driven]
fn validate_envelope(envelope: &TransportEnvelope, request: &GraphFetchRequest) -> molten_node_host::error::Result<()> {
    validate_ref(&envelope.transport_observation_ref, molten_preserves_shell::FieldLabel("DAG transport observation"))?;
    let is_request_matched =
        envelope.object_ref == request.object_ref && envelope.assigned_peer == request.assigned_peer;
    let is_size_in_bounds = envelope.encoded_bytes > 0 && envelope.encoded_bytes <= MAX_DAG_BYTES;
    if !is_request_matched || !is_size_in_bounds {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "DAG transport envelope was unsolicited, misassigned, or over-bound",
        ));
    }
    Ok(())
}

fn validate_ref(reference: &str, field: molten_preserves_shell::FieldLabel<'_>) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::validate_content_ref(reference).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness(format!("{} is not a canonical content reference", field.0))
    })
}

use super::*;

// r[impl molten.audit_f03.no_blind_replay]
// r[impl molten.audit_f03.uncertainty]
pub(in crate::hostd) fn run(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    store: &mut crate::dedupe::PublicationStore<'_>,
    action: impl FnOnce() -> crate::failures::Result<super::super::store::tracking::ObservedControlDispatch>,
) -> crate::failures::Result<super::super::store::tracking::ObservedControlDispatch> {
    store.require_healthy()?;
    let mut intents = prepare(root, request, store)?;
    let result = (|| {
        let observed = action()?;
        complete_intents(root, request, store, &mut intents)?;
        Ok(observed)
    })();
    match result {
        Ok(observed) => Ok(observed),
        Err(error) if intents.is_empty() => Err(error),
        Err(error) => match store.quarantine() {
            Ok(()) => Err(error),
            Err(quarantine_error) => Err(crate::failures::Failure::invalid_harness(format!(
                "ingress dispatch outcome unknown: {error}; quarantine persistence failed: {quarantine_error}"
            ))),
        },
    }
}

fn prepare(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    store: &mut crate::dedupe::PublicationStore<'_>,
) -> crate::failures::Result<Vec<crate::dedupe::PublicationIntent>> {
    let mut intents = store.for_payload(&request.request_ref)?;
    if intents.is_empty() {
        return Ok(intents);
    }
    let evidence = observations::ControlEvidence::read(root, request)?;
    let mut needs_queue_observation = false;
    for intent in &intents {
        match classify(request, store, intent, &evidence)? {
            PublicationDecision::ReusePublication => {}
            PublicationDecision::RepairQueueReceipt => needs_queue_observation = true,
            PublicationDecision::CheckDedup
            | PublicationDecision::PublishFresh
            | PublicationDecision::RecoverPublication
            | PublicationDecision::CompletedDispatch
            | PublicationDecision::Conflict
            | PublicationDecision::OutcomeUnknown
            | PublicationDecision::Rejected => {
                return Err(crate::failures::Failure::invalid_harness(
                    "ingress publication is unresolved; dispatch is blocked",
                ));
            }
        }
    }
    if needs_queue_observation {
        effects::publish_queue(root, request, "publication-observed")?;
    }
    for intent in &mut intents {
        transition(store, intent, PublicationPhase::Dispatching)?;
    }
    debug_assert!(!intents.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    Ok(intents)
}

pub(in crate::hostd) fn complete(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    store: &mut crate::dedupe::PublicationStore<'_>,
) -> crate::failures::Result<()> {
    store.require_healthy()?;
    let mut intents = store.for_payload(&request.request_ref)?;
    complete_intents(root, request, store, &mut intents)
}

fn complete_intents(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    store: &mut crate::dedupe::PublicationStore<'_>,
    intents: &mut [crate::dedupe::PublicationIntent],
) -> crate::failures::Result<()> {
    if intents.is_empty() {
        return Ok(());
    }
    let evidence = observations::ControlEvidence::read(root, request)?;
    for intent in intents.iter() {
        if classify(request, store, intent, &evidence)? != PublicationDecision::CompletedDispatch {
            return Err(crate::failures::Failure::invalid_harness(
                "completed ingress dispatch lacks exact durable result observations",
            ));
        }
    }
    for intent in intents {
        transition(store, intent, PublicationPhase::Dispatched)?;
    }
    Ok(())
}

fn classify(
    request: &crate::kernel::ControlRequest,
    store: &crate::dedupe::PublicationStore<'_>,
    intent: &crate::dedupe::PublicationIntent,
    evidence: &observations::ControlEvidence,
) -> crate::failures::Result<PublicationDecision> {
    Ok(reconcile(&ReconcileInput {
        operation_ref: &intent.operation_ref,
        request_ref: &request.request_ref,
        operation: &request.operation,
        dedup: DedupObservation::Duplicate,
        intent: Some(PublicationIntentObservation {
            operation_ref: &intent.operation_ref,
            request_ref: &intent.payload_ref,
            phase: state::phase(intent)?,
        }),
        inbox: evidence.inbox_observation(),
        queue: evidence.queue_observation(),
        dispatch: evidence.dispatch_observation(request),
        quarantine: store.quarantine_status(),
    }))
}

fn transition(
    store: &mut crate::dedupe::PublicationStore<'_>,
    intent: &mut crate::dedupe::PublicationIntent,
    next: PublicationPhase,
) -> crate::failures::Result<()> {
    if state::phase(intent)? != next {
        let value = state::metadata(next);
        store.update(intent, &value)?;
        intent.metadata = value;
    }
    Ok(())
}

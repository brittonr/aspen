use super::*;

pub(super) fn metadata(phase: PublicationPhase) -> preserves::IOValue {
    let phase = match phase {
        PublicationPhase::Reserved => "reserved",
        PublicationPhase::Publishing => "publishing",
        PublicationPhase::Published => "published",
        PublicationPhase::Dispatching => "dispatching",
        PublicationPhase::Dispatched => "dispatched",
    };
    crate::codec::record("node-ingress-publication-v1", vec![
        crate::codec::string("molten.node.ingress-publication.v1"),
        crate::codec::record("phase", vec![crate::codec::string(phase)]),
    ])
}

pub(super) fn phase(intent: &crate::dedupe::PublicationIntent) -> crate::failures::Result<PublicationPhase> {
    let fields = intent
        .metadata
        .collect_simple_record("node-ingress-publication-v1", Some(2))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected node ingress publication state"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        "molten.node.ingress-publication.v1",
        crate::codec::FieldLabel("node ingress publication state"),
    )?;
    match super::super::records::fields::record_string(&fields[1], "phase")?.as_str() {
        "reserved" => Ok(PublicationPhase::Reserved),
        "publishing" => Ok(PublicationPhase::Publishing),
        "published" => Ok(PublicationPhase::Published),
        "dispatching" => Ok(PublicationPhase::Dispatching),
        "dispatched" => Ok(PublicationPhase::Dispatched),
        _ => Err(crate::failures::Failure::invalid_harness("unsupported node ingress publication phase")),
    }
}

pub(super) fn transition(
    store: &mut crate::dedupe::PublicationStore<'_>,
    intent: &mut Option<crate::dedupe::PublicationIntent>,
    next: PublicationPhase,
) -> crate::failures::Result<()> {
    if let Some(intent) = intent
        && phase(intent)? != next
    {
        let value = metadata(next);
        store.update(intent, &value)?;
        intent.metadata = value;
    }
    Ok(())
}

pub(super) fn decide(
    envelope: &ControlIngressEnvelope,
    store: &crate::dedupe::PublicationStore<'_>,
    intent: Option<&crate::dedupe::PublicationIntent>,
    evidence: &observations::ControlEvidence,
    dedup: DedupObservation,
) -> crate::failures::Result<PublicationDecision> {
    let intent = intent
        .map(|intent| {
            Ok::<_, crate::failures::Failure>(PublicationIntentObservation {
                operation_ref: &intent.operation_ref,
                request_ref: &intent.payload_ref,
                phase: phase(intent)?,
            })
        })
        .transpose()?;
    debug_assert!(!envelope.operation_ref.is_empty());
    debug_assert!(!envelope.request.request_ref.is_empty());
    Ok(reconcile(&ReconcileInput {
        operation_ref: &envelope.operation_ref,
        request_ref: &envelope.request.request_ref,
        operation: &envelope.request.operation,
        dedup,
        intent,
        inbox: evidence.inbox_observation(),
        queue: evidence.queue_observation(),
        dispatch: evidence.dispatch_observation(&envelope.request),
        quarantine: store.quarantine_status(),
    }))
}

pub(super) fn denied(
    decision: PublicationDecision,
    diagnostic: impl Into<String>,
) -> super::super::checks::delivery::EnqueueOutcome {
    super::super::checks::delivery::EnqueueOutcome {
        phase: match decision {
            PublicationDecision::Conflict => "publication-conflict",
            PublicationDecision::OutcomeUnknown => "outcome-unknown",
            PublicationDecision::CheckDedup
            | PublicationDecision::PublishFresh
            | PublicationDecision::RecoverPublication
            | PublicationDecision::RepairQueueReceipt
            | PublicationDecision::ReusePublication
            | PublicationDecision::CompletedDispatch
            | PublicationDecision::Rejected => "duplicate-or-deny",
        },
        diagnostics: vec![diagnostic.into()],
        ..super::super::checks::delivery::EnqueueOutcome::default()
    }
}

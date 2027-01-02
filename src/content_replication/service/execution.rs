use super::*;

struct DispatchPorts<'a> {
    content: &'a mut dyn ContentPort,
    transport: &'a mut dyn TransportPort,
    durable: &'a mut dyn DurablePort,
    retention: &'a mut dyn RetentionPort,
    observations: &'a mut dyn ObservationPort,
    receipts: &'a mut dyn ReceiptPort,
}

struct ActionPorts<'a> {
    content: &'a mut dyn ContentPort,
    transport: &'a mut dyn TransportPort,
    retention: &'a mut dyn RetentionPort,
}

pub(super) struct DispatchOutcome<'a> {
    pub(super) operations: Vec<PriorOperation>,
    pub(super) durable: &'a mut dyn DurablePort,
    pub(super) observations: &'a mut dyn ObservationPort,
    pub(super) receipts: &'a mut dyn ReceiptPort,
}

pub(super) fn execute_actions<'a>(
    manifest: &Manifest,
    plan: &Plan,
    history: &[PriorOperation],
    evidence_refs: &mut impl crate::bounded::VecSink<String>,
    ports: ReconcilePorts<'a>,
) -> crate::failures::Result<DispatchOutcome<'a>> {
    let replays = index_replays(plan, history)?;
    let execution_ports = DispatchPorts {
        content: ports.content,
        transport: ports.transport,
        durable: ports.durable,
        retention: ports.retention,
        observations: ports.observations,
        receipts: ports.receipts,
    };
    let mut operations = history.to_vec();
    for action in &plan.actions {
        if is_data_action(action)
            && let Some(operation) = replays.get(action.operation_id.as_str())
        {
            if let Some(result_ref) = &operation.result_ref {
                evidence_refs.push_item(result_ref.clone());
            }
            continue;
        }
        let mut action_ports = ActionPorts {
            content: &mut *execution_ports.content,
            transport: &mut *execution_ports.transport,
            retention: &mut *execution_ports.retention,
        };
        if let Some(operation) = execute_action(manifest, action, evidence_refs, &mut action_ports)? {
            let canonical = canonical_operation(&operation)?;
            let durable_ref = execution_ports.durable.store_operation(&operation)?;
            validate_ref(&durable_ref, crate::codec::FieldLabel("replication durable operation"))?;
            execution_ports.observations.publish_operation(&canonical)?;
            evidence_refs.push_item(durable_ref);
            evidence_refs.push_item(canonical.record_ref);
            operations.push(operation);
        }
    }
    debug_assert!(operations.len() >= history.len());
    debug_assert_eq!(replays.len(), history.len());
    Ok(DispatchOutcome {
        operations,
        durable: execution_ports.durable,
        observations: execution_ports.observations,
        receipts: execution_ports.receipts,
    })
}

fn execute_action(
    manifest: &Manifest,
    action: &Action,
    evidence_refs: &mut impl crate::bounded::VecSink<String>,
    ports: &mut ActionPorts<'_>,
) -> crate::failures::Result<Option<PriorOperation>> {
    match action.kind {
        ActionKind::Defer => Ok(None),
        ActionKind::Cleanup => {
            execute_cleanup(manifest, action, &mut *ports.content, &mut *ports.retention, evidence_refs).map(Some)
        }
        ActionKind::Transfer | ActionKind::Repair | ActionKind::Handoff => {
            execute_transfer(manifest, action, ports, evidence_refs).map(Some)
        }
    }
}

// r[impl molten.content_replication.receiver_driven]
// r[impl molten.content_replication.retention_confidentiality]
// r[impl molten.content_replication.resources_failures]
fn execute_transfer(
    manifest: &Manifest,
    action: &Action,
    ports: &mut ActionPorts<'_>,
    evidence_refs: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<PriorOperation> {
    let ActionPorts {
        content,
        transport,
        retention,
    } = ports;
    let pin = retention.acquire_pin(action)?;
    validate_pin(manifest, action, &pin)?;
    debug_assert!(!pin.pin_ref.is_empty());
    evidence_refs.push_item(pin.pin_ref);
    let outcome = transport.fetch(action)?;
    let (outcome, result_ref) = match outcome {
        TransferOutcome::Received(envelope) => {
            validate_envelope(manifest, action, &envelope)?;
            if let Some(envelope_ref) = retention.verify_erasure_barrier(action, &envelope)? {
                validate_ref(&envelope_ref, crate::codec::FieldLabel("replication erasure barrier envelope"))?;
                evidence_refs.push_item(envelope_ref);
            }
            evidence_refs.push_item(envelope.transfer_ref.clone());
            evidence_refs.push_item(envelope.transport_verification_ref.clone());
            let verification = content.verify(action, &envelope)?;
            validate_verification(manifest, action, &verification)?;
            evidence_refs.push_item(verification.verification_ref.clone());
            (OperationOutcome::Verified, Some(verification.verification_ref))
        }
        TransferOutcome::Cancelled(reference) => (OperationOutcome::Cancelled, Some(reference)),
        TransferOutcome::Uncertain(reference) => (OperationOutcome::Uncertain, Some(reference)),
        TransferOutcome::Unavailable(reference) | TransferOutcome::TimedOut(reference) => {
            (OperationOutcome::Failed, Some(reference))
        }
    };
    debug_assert!(result_ref.is_some());
    operation_from_action(manifest, action, outcome, result_ref)
}

// r[impl molten.content_replication.retention_confidentiality]
fn execute_cleanup(
    manifest: &Manifest,
    action: &Action,
    content: &mut dyn ContentPort,
    retention: &mut dyn RetentionPort,
    evidence_refs: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<PriorOperation> {
    let admission = retention.authorize_cleanup(action)?;
    validate_cleanup(manifest, action, &admission)?;
    let cleanup_ref = content.cleanup(action, &admission)?;
    validate_ref(&cleanup_ref, crate::codec::FieldLabel("replication cleanup observation"))?;
    evidence_refs.push_item(admission.cleanup_ref);
    evidence_refs.push_item(cleanup_ref.clone());
    operation_from_action(manifest, action, OperationOutcome::Verified, Some(cleanup_ref))
}

fn operation_from_action(
    manifest: &Manifest,
    action: &Action,
    outcome: OperationOutcome,
    result_ref: Option<String>,
) -> crate::failures::Result<PriorOperation> {
    Ok(PriorOperation {
        operation_id: action.operation_id.clone(),
        content_ref: action.content_ref.clone(),
        source_peer: action.source_peer.clone(),
        target_peer: action.target_peer.clone(),
        generation: manifest.generation,
        membership_epoch: manifest.membership_epoch,
        placement_epoch: manifest.placement_epoch,
        attempt: action.attempt,
        outcome,
        result_ref,
    })
}

pub(super) struct ReceiptInput<'a> {
    pub(super) instance: &'a ServiceInstance,
    pub(super) plan: &'a Plan,
    pub(super) status: &'a Status,
    pub(super) canonical_status: &'a CanonicalMirrorEntry,
    pub(super) operations: Vec<PriorOperation>,
    pub(super) evidence_refs: Vec<String>,
}

// r[impl molten.audit_f07.receipt_decision]
// r[impl molten.audit_f05.authority_preservation]
pub(super) fn build_receipt(input: ReceiptInput<'_>) -> ExecutionReceipt {
    let ReceiptInput {
        instance,
        plan,
        status,
        canonical_status,
        operations,
        evidence_refs,
    } = input;
    let is_status_settled =
        status.under_replicated.is_empty() && status.active_operations.is_empty() && status.failures.is_empty();
    let decision = if plan.decision == Decision::Denied {
        ReceiptDecision::Denied
    } else if plan.decision == Decision::Ready && is_status_settled {
        ReceiptDecision::Complete
    } else {
        ReceiptDecision::Partial
    };
    debug_assert!(!plan.plan_ref.is_empty());
    debug_assert!(!canonical_status.record_ref.is_empty());
    ExecutionReceipt {
        decision,
        service_id: instance.manifest.service_id.clone(),
        generation: instance.manifest.generation,
        plan_ref: plan.plan_ref.clone(),
        status_ref: canonical_status.record_ref.clone(),
        operations,
        evidence_refs,
        issues: plan.issues.clone(),
        non_claims: NON_CLAIMS.iter().map(ToString::to_string).collect(),
    }
}

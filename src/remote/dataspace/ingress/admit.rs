use super::super::*;

pub fn apply_delivered_envelope(state: &mut RuntimeState, envelope: &Envelope) -> Result<Vec<RuntimeEvent>> {
    validate_envelope_identity(envelope)?;
    let actor = remote_actor_id(envelope);
    let payload = crate::engine::runtime_value(&envelope.payload)?;
    let step = remote_operation_step(envelope, &actor, payload)?;
    Ok(state.apply_step(&step))
}

pub fn admit_and_apply_delivered_envelope(
    state: &mut RuntimeState,
    delivery: &Delivery,
    evidence: &DeliveryEvidence,
) -> Result<Applied> {
    validate_delivery_evidence(&delivery.envelope, evidence)?;
    let transport_receipt_ref = canonical_hash(&delivery.receipt_value)?;
    let turn_journal_context_ref = turn_journal_context_ref(delivery)?;
    let mut turn_context_refs = vec![turn_journal_context_ref.clone()];
    turn_context_refs.push(transport_receipt_ref.clone());
    let admission_receipt_value = remote_admission_receipt_value(AdmissionReceiptInput {
        decision: "pass",
        envelope: &delivery.envelope,
        transport_receipt_ref: &transport_receipt_ref,
        evidence,
        turn_context_refs: &turn_context_refs,
        diagnostics: Vec::new(),
    });
    let events = apply_delivered_envelope(state, &delivery.envelope)?;
    Ok(Applied {
        events,
        admission_receipt_value,
        turn_journal_context_ref,
    })
}

pub fn admit_and_apply_delivered_envelope_idempotent(
    idempotency_root: &Path,
    state: &mut RuntimeState,
    delivery: &Delivery,
    evidence: &DeliveryEvidence,
    gap_policy: crate::dedupe::GapPolicy,
) -> Result<IdempotentApplied> {
    validate_delivery_evidence(&delivery.envelope, evidence)?;
    let transport_receipt_ref = canonical_hash(&delivery.receipt_value)?;
    let turn_journal_context_ref = turn_journal_context_ref(delivery)?;
    let mut turn_context_refs = vec![turn_journal_context_ref.clone()];
    turn_context_refs.push(transport_receipt_ref.clone());
    let admission_receipt_value = remote_admission_receipt_value(AdmissionReceiptInput {
        decision: "pass",
        envelope: &delivery.envelope,
        transport_receipt_ref: &transport_receipt_ref,
        evidence,
        turn_context_refs: &turn_context_refs,
        diagnostics: Vec::new(),
    });
    let admission_receipt_ref = canonical_hash(&admission_receipt_value)?;
    let idempotency = crate::dedupe::check(crate::dedupe::CheckInput {
        root: idempotency_root,
        scope_profile: crate::dedupe::SCOPE_REMOTE_TOPIC,
        scope_ref: &crate::dedupe::remote_topic_scope_ref(crate::dedupe::RemoteTopicScope {
            topic: &delivery.envelope.topic,
            consumer_peer: &delivery.envelope.to_peer,
        })?,
        producer: &remote_actor_id(&delivery.envelope),
        consumer: &delivery.envelope.to_peer,
        sequence: delivery.envelope.sequence,
        intent: &format!("remote-dataspace-{}", delivery.envelope.operation.as_str()),
        payload_ref: &canonical_hash(&delivery.envelope.payload)?,
        policy_refs: &envelope_policy_refs(&delivery.envelope.capability_refs, &delivery.envelope.evidence_refs)?,
        evidence_refs: &[transport_receipt_ref],
        semantic_result_ref: Some(&admission_receipt_ref),
        gap_policy,
    })?;
    let events = if idempotency.should_commit_side_effect {
        apply_delivered_envelope(state, &delivery.envelope)?
    } else {
        Vec::new()
    };
    Ok(IdempotentApplied {
        events,
        admission_receipt_value,
        turn_journal_context_ref,
        idempotency_receipt_value: idempotency.receipt.value,
        operation_ref: idempotency.operation.operation_ref,
        prior_semantic_result_ref: idempotency.prior_semantic_result_ref,
    })
}

pub fn deny_admission_receipt_value(
    envelope: &Envelope,
    transport_receipt_ref: &str,
    diagnostics: Vec<String>,
) -> IoValue {
    remote_admission_receipt_value(AdmissionReceiptInput {
        decision: "deny",
        envelope,
        transport_receipt_ref,
        evidence: &DeliveryEvidence::default(),
        turn_context_refs: &[],
        diagnostics,
    })
}

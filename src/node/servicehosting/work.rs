pub(super) mod migration;

pub(super) fn submit<A: super::AuthorityPort, R: super::RuntimePort>(
    host: &mut super::Host<A, R>,
    member: &str,
    presentation: crate::system_extension::WorkPresentation,
    payload: crate::system_extension::GuestCallbackValue,
    logical_tick: u64,
) -> crate::failures::Result<()> {
    let group_id = host.member_group(member)?;
    host.available_group(&group_id, logical_tick)?;
    let instance = host.state.members.get(member).ok_or_else(|| super::invalid("unknown work member"))?;
    crate::codec::ContentRef::parse(&presentation.work_ref)?;
    crate::system_extension::admit_callback_value(&payload, super::MAX_HOST_PAYLOAD_BYTES as u64)
        .map_err(|error| super::invalid(format!("durable work payload denied: {error:?}")))?;
    let is_current_instance = presentation.generation == instance.lifecycle.generation
        && presentation.incarnation == instance.lifecycle.incarnation;
    let is_admissible = instance.is_accepting_ingress && !host.state.work.contains_key(&presentation.work_ref);
    if !is_current_instance || !is_admissible {
        return Err(super::invalid("work is stale, duplicate, or member is fenced"));
    }
    let input_ref = submission_ref(&presentation, &payload)?;
    debug_assert!(is_current_instance && is_admissible);
    debug_assert!(!input_ref.is_empty());
    host.admit(
        super::OperationSpec {
            operation: "submit",
            subject: member,
            input_ref: &input_ref,
        },
        logical_tick,
    )?;
    let mut next = host.state.clone();
    next.work.insert(presentation.work_ref.clone(), super::Work {
        member: member.to_string(),
        presentation,
        payload,
        claim: None,
        state: super::WorkState::Pending,
        receipt_ref: None,
        migrations: Vec::new(),
    });
    next.groups.get_mut(&group_id).ok_or_else(|| super::invalid("unknown work group"))?.last_tick = logical_tick;
    host.commit(next)
}

pub(super) fn readmit<A: super::AuthorityPort, R: super::RuntimePort>(
    host: &mut super::Host<A, R>,
    work_spec: super::MemberWork<'_>,
    logical_tick: u64,
) -> crate::failures::Result<crate::system_extension::DeliveryClaim> {
    let super::MemberWork { member, work_ref } = work_spec;
    let group_id = host.member_group(member)?;
    host.available_group(&group_id, logical_tick)?;
    let instance = host.state.members.get(member).ok_or_else(|| super::invalid("unknown work member"))?;
    let work = host.state.work.get(work_ref).ok_or_else(|| super::invalid("unknown durable work"))?;
    let is_owned_durable = work.member == member
        && work.presentation.class == crate::system_extension::WorkClass::Durable
        && work.presentation.generation == instance.lifecycle.generation;
    let is_readmittable =
        instance.is_accepting_ingress && !matches!(work.state, super::WorkState::Unknown | super::WorkState::Completed);
    if !is_owned_durable || !is_readmittable {
        return Err(super::invalid(
            "work cannot be readmitted: wrong owner/class/generation, fenced, or uncertain/complete",
        ));
    }
    let receipt = host.admit(
        super::OperationSpec {
            operation: "readmit",
            subject: member,
            input_ref: work_ref,
        },
        logical_tick,
    )?;
    let claim = claim_for(&host.state, ClaimSpec {
        member,
        work_ref,
        receipt: &receipt,
    })?;
    let mut next = host.state.clone();
    let work = next.work.get_mut(work_ref).ok_or_else(|| super::invalid("durable work disappeared"))?;
    work.claim = Some(claim.clone());
    work.state = super::WorkState::Claimed;
    next.groups.get_mut(&group_id).ok_or_else(|| super::invalid("unknown work group"))?.last_tick = logical_tick;
    host.commit(next)?;
    debug_assert!(is_owned_durable && is_readmittable);
    debug_assert!(!claim.claim_ref.is_empty());
    Ok(claim)
}

// r[impl molten.system_extension.native_effect_completion]
// r[impl molten.system_extension.native_effect_uncertainty]
pub(super) fn deliver<A: super::AuthorityPort, R: super::RuntimePort>(
    host: &mut super::Host<A, R>,
    input: &super::DeliveryInput,
) -> crate::failures::Result<super::RuntimeDelivery> {
    let group_id = host.member_group(&input.member)?;
    host.available_group(&group_id, input.logical_tick)?;
    let instance = host.state.members.get(&input.member).ok_or_else(|| super::invalid("unknown work member"))?;
    let work = host
        .state
        .work
        .get(&input.presentation.work_ref)
        .ok_or_else(|| super::invalid("unknown retained work"))?;
    let is_matching_work =
        work.member == input.member && work.presentation == input.presentation && work.payload == input.ingress.payload;
    let is_deliverable_state =
        instance.is_accepting_ingress && !matches!(work.state, super::WorkState::Unknown | super::WorkState::Completed);
    let is_matching_claim = work.claim.as_ref().map(|claim| claim.claim_ref.as_str()) == input.claim_ref.as_deref();
    if !is_matching_work || !is_deliverable_state || !is_matching_claim {
        return Err(super::invalid("delivery differs from retained work/current claim or member is fenced"));
    }
    debug_assert!(is_matching_work && is_deliverable_state);
    debug_assert!(is_matching_claim);
    crate::system_extension::admit_work_delivery(&instance.lifecycle, &input.presentation, work.claim.as_ref())
        .map_err(|issues| super::invalid(format!("work delivery denied: {issues:?}")))?;
    let input_ref = ingress_ref(input)?;
    host.admit(
        super::OperationSpec {
            operation: "deliver",
            subject: &input.member,
            input_ref: &input_ref,
        },
        input.logical_tick,
    )?;
    let mut next = host.state.clone();
    next.work
        .get_mut(&input.presentation.work_ref)
        .ok_or_else(|| super::invalid("work disappeared"))?
        .state = super::WorkState::Unknown;
    next.groups.get_mut(&group_id).ok_or_else(|| super::invalid("unknown work group"))?.last_tick = input.logical_tick;
    host.commit(next)?;
    let result = host.runtime.deliver(&input.member, &input.ingress, input.logical_tick)?;
    let observed = host.runtime.instance(&input.member)?;
    let mut next = host.state.clone();
    next.members.insert(input.member.clone(), observed);
    let work = next.work.get_mut(&input.presentation.work_ref).ok_or_else(|| super::invalid("work disappeared"))?;
    apply_delivery_result(work, &result);
    host.commit(next)?;
    Ok(result)
}

fn apply_delivery_result(work: &mut super::Work, result: &super::RuntimeDelivery) {
    match &result.dispatch {
        crate::system_extension::DispatchResult::Executed {
            receipt,
            approved_effects,
            ..
        } => {
            work.receipt_ref = Some(receipt.receipt_ref.clone());
            match &result.effects {
                super::NativeEffectDisposition::NotRequested if approved_effects.is_empty() => {
                    work.state = super::WorkState::Completed;
                }
                super::NativeEffectDisposition::Completed(completions)
                    if !approved_effects.is_empty() && completions.len() == approved_effects.len() =>
                {
                    work.receipt_ref = completions.last().cloned();
                    work.state = super::WorkState::Completed;
                }
                _ => {}
            }
        }
        crate::system_extension::DispatchResult::Failed { receipt, .. } => {
            work.receipt_ref = Some(receipt.receipt_ref.clone())
        }
        crate::system_extension::DispatchResult::Deferred { .. } => {
            work.receipt_ref = Some(result.admission.acknowledgement_ref.clone())
        }
    }
    debug_assert!(work.receipt_ref.is_some());
    debug_assert!(!result.admission.acknowledgement_ref.is_empty());
}

pub(super) fn ingress_ref(input: &super::DeliveryInput) -> crate::failures::Result<String> {
    let ingress = &input.ingress;
    debug_assert!(!input.presentation.work_ref.is_empty());
    debug_assert!(!ingress.request_ref.is_empty());
    crate::codec::canonical_hash(&crate::codec::record("host-delivery-input-v1", vec![
        crate::codec::string(&input.presentation.work_ref),
        super::codec::optional(input.claim_ref.as_deref()),
        crate::codec::string(&ingress.schema),
        crate::codec::string(&ingress.request_ref),
        crate::codec::string(&ingress.endpoint_ref),
        crate::codec::string(&ingress.peer_ref),
        crate::codec::string(&ingress.service_id),
        crate::codec::string(&ingress.manifest_ref),
        crate::codec::u64_value(ingress.generation.get()),
        crate::codec::string(&ingress.authority_ref),
        crate::codec::string(&ingress.policy_ref),
        crate::codec::string(&ingress.resource_ref),
        crate::codec::string(&ingress.transport_profile_ref),
        crate::codec::string(&ingress.alpn),
        crate::codec::string(&ingress.framing),
        crate::codec::string(&ingress.payload.value_ref),
        crate::codec::u64_value(ingress.accounted_bytes),
    ]))
}

pub(super) struct ClaimSpec<'a> {
    pub(super) member: &'a str,
    pub(super) work_ref: &'a str,
    pub(super) receipt: &'a str,
}

pub(super) fn claim_for(
    state: &super::State,
    spec: ClaimSpec<'_>,
) -> crate::failures::Result<crate::system_extension::DeliveryClaim> {
    let lifecycle = &state.members.get(spec.member).ok_or_else(|| super::invalid("unknown claim member"))?.lifecycle;
    let claim_ref = crate::codec::canonical_hash(&crate::codec::record("host-current-claim-v1", vec![
        crate::codec::string(spec.work_ref),
        crate::codec::string(spec.member),
        crate::codec::u64_value(lifecycle.generation.get()),
        crate::codec::u64_value(lifecycle.incarnation.get()),
        crate::codec::u64_value(state.revision),
        crate::codec::string(spec.receipt),
    ]))?;
    Ok(crate::system_extension::DeliveryClaim {
        claim_ref,
        class: crate::system_extension::WorkClass::Durable,
        generation: lifecycle.generation,
        incarnation: lifecycle.incarnation,
    })
}

pub(super) fn submission_ref(
    presentation: &crate::system_extension::WorkPresentation,
    payload: &crate::system_extension::GuestCallbackValue,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("host-work-submit-v1", vec![
        crate::codec::string(&presentation.work_ref),
        crate::codec::string(presentation.class.as_str()),
        crate::codec::u64_value(presentation.generation.get()),
        crate::codec::u64_value(presentation.incarnation.get()),
        crate::codec::string(&payload.value_ref),
    ]))
}

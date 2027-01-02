//! Bounded dormant durable staging in the existing Host work owner.

use crate::node_service_hosting::AuthorityPort;
use crate::node_service_hosting::RuntimePort;

/// Describe staging exactly these durable bytes while the current native actor is Drained.
/// This grants no authority, runs no callback, and does not reopen ingress.
pub(super) fn stage_preview<A: AuthorityPort, R: RuntimePort>(
    host: &crate::node_service_hosting::Host<A, R>,
    member: &str,
    presentation: &crate::system_extension::WorkPresentation,
    payload: &crate::system_extension::GuestCallbackValue,
    logical_tick: u64,
) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
    let current = host.actor_current(member, logical_tick)?;
    let is_drained =
        current.lifecycle.phase == crate::system_extension::LifecyclePhase::Drained && !current.is_accepting_ingress;
    let is_current_durable = presentation.class == crate::system_extension::WorkClass::Durable
        && presentation.generation == current.lifecycle.generation
        && presentation.incarnation == current.lifecycle.incarnation;
    let has_capacity = !host.state.work.contains_key(&presentation.work_ref)
        && host.state.work.len() < crate::node_service_hosting::MAX_HOST_WORK;
    if !is_drained || !is_current_durable || !has_capacity {
        return Err(crate::node_service_hosting::invalid(
            "dormant staging requires current Drained durable work with available unique bounded storage",
        ));
    }
    debug_assert!(is_drained && is_current_durable);
    debug_assert!(has_capacity);
    crate::codec::ContentRef::parse(&presentation.work_ref)?;
    crate::system_extension::admit_callback_value(payload, crate::node_service_hosting::MAX_HOST_PAYLOAD_BYTES as u64)
        .map_err(|error| crate::node_service_hosting::invalid(format!("dormant work payload denied: {error:?}")))?;
    let submission = crate::node_service_hosting::work::submission_ref(presentation, payload)?;
    let input_ref = crate::codec::canonical_hash(&crate::codec::record("host-actor-dormant-submit-v1", vec![
        crate::system_extension::canonical_instance_record(&current)?.value,
        crate::codec::string(submission),
    ]))?;
    host.request(
        crate::node_service_hosting::OperationSpec {
            operation: "actor-submit-dormant",
            subject: member,
            input_ref: &input_ref,
        },
        logical_tick,
    )
}

/// Persist durable work in the same Host store under exact current authority, without a
/// callback. The dormant generation/incarnation stays explicit. Recovery requires existing
/// Host readmission to mint its actual new-incarnation claim before any later native
/// delivery is admitted.
pub(super) fn stage_submit<A: AuthorityPort, R: RuntimePort>(
    host: &mut crate::node_service_hosting::Host<A, R>,
    member: &str,
    presentation: crate::system_extension::WorkPresentation,
    payload: crate::system_extension::GuestCallbackValue,
    logical_tick: u64,
) -> crate::failures::Result<()> {
    let request = stage_preview(host, member, &presentation, &payload, logical_tick)?;
    host.admit(
        crate::node_service_hosting::OperationSpec {
            operation: &request.operation,
            subject: member,
            input_ref: &request.input_ref,
        },
        logical_tick,
    )?;
    let group_id = host.member_group(member)?;
    let mut next = host.state.clone();
    next.work.insert(presentation.work_ref.clone(), crate::node_service_hosting::Work {
        member: member.to_string(),
        presentation,
        payload,
        claim: None,
        state: crate::node_service_hosting::WorkState::Pending,
        receipt_ref: None,
        migrations: Vec::new(),
    });
    next.groups
        .get_mut(&group_id)
        .ok_or_else(|| crate::node_service_hosting::invalid("unknown dormant work group"))?
        .last_tick = logical_tick;
    debug_assert!(!request.input_ref.is_empty());
    debug_assert!(next.work.len() <= crate::node_service_hosting::MAX_HOST_WORK);
    host.commit(next)
}

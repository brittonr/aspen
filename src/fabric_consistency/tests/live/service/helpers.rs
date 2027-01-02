use super::*;

/// A superseded timer still queued after the re-arm is a benign no-op, not a fatal denial.
pub(super) async fn assert_stale_timer_is_a_no_op<P: BoundLiveReplicaEffectPorts>(
    service: &mut ScopedLiveReplica<P>,
    timer_ref: String,
) {
    let before = service.state().clone();
    let stale = service.handle_event(ReplicaEvent::ElectionTimeout { timer_ref }).await;
    assert!(matches!(&stale, ReplicaExecutionOutcome::Applied(executed) if executed.observations.is_empty()));
    assert_eq!(service.state(), &before);
}

/// Node B's grant of the pre-vote node A sent it, answered by node B's own started replica, as
/// the message event that delivers it to node A.
pub(super) fn pre_vote_grant(
    host: &crate::system_extension::Dispatcher<TestExecutor>,
    group: &Group,
    replica_profile: &ReplicaProfile,
    sent: &[ReplicaMessageEnvelope],
) -> ReplicaEvent {
    let node_b = plan_replica_start_for_host(
        host,
        group.clone(),
        NODE_B.to_string(),
        membership(group),
        replica_profile.clone(),
    )
    .expect("node B start plan")
    .state;
    let pre_vote = sent
        .iter()
        .find(|envelope| envelope.to == NODE_B && matches!(envelope.message, Message::PreVote { .. }))
        .expect("pre-vote sent to node B")
        .clone();
    let answer = apply_replica_event(&node_b, ReplicaEvent::Message { envelope: pre_vote }).expect("node B answer");
    let grant = answer
        .effects
        .into_iter()
        .find_map(|effect| {
            let ReplicaEffect::Send { envelope } = effect else {
                return None;
            };
            (envelope.to == NODE_A).then_some(envelope)
        })
        .expect("node B response");
    assert!(matches!(grant.message, Message::PreVoteResponse { granted: true, .. }));
    debug_assert_eq!(grant.to, NODE_A);
    ReplicaEvent::Message { envelope: grant }
}

pub(super) fn assert_substituted_identity_denied(
    runtime_identity: &ReplicaRuntimePortIdentity,
    plan: &ReplicaStartPlan,
) {
    let mut mismatched_identity = runtime_identity.clone();
    mismatched_identity.protocol_ref = test_ref("substituted-runtime-protocol");
    let mismatch = validate_replica_runtime_identity_for_start(&mismatched_identity, plan)
        .expect_err("substituted runtime identity must deny before effects");
    assert!(mismatch.to_string().contains("does not match the admitted start plan"));
}

pub(super) fn application_port_for(group: &Group) -> AdmittedReplicaPort<ApplicationHandler> {
    AdmittedReplicaPort::new(
        ServiceReplicaConfig {
            group_binding_ref: group.binding_ref.clone(),
            application_manifest_ref: group.application_manifest_ref.clone(),
            handler_ref: test_ref("service-application-binding"),
            command_schema_refs: std::collections::BTreeSet::from([test_ref("service-command-schema")]),
            initial_applied_index: INITIAL_COMMIT_INDEX,
        },
        ApplicationHandler,
    )
    .expect("application port")
}

pub(super) fn runtime_identity(plan: &ReplicaStartPlan) -> ReplicaRuntimePortIdentity {
    ReplicaRuntimePortIdentity {
        service_id: plan.service_id.clone(),
        service_generation: plan.state.profile.service_generation,
        group_binding_ref: plan.state.profile.group_binding_ref.clone(),
        application_manifest_ref: plan.application_manifest_ref.clone(),
        protocol_ref: plan.state.profile.protocol_ref.clone(),
        durable_log_ref: plan.state.profile.durable_log_ref.clone(),
        snapshot_store_ref: plan.state.profile.snapshot_store_ref.clone(),
        timer_profile_ref: plan.state.profile.timer_profile_ref.clone(),
        entropy_profile_ref: plan.state.profile.entropy_profile_ref.clone(),
        membership_ref: plan.state.membership.membership_ref.clone(),
        placement_ref: plan.state.profile.placement_ref.clone(),
        fencing_ref: plan.state.profile.fencing_ref.clone(),
        supervision_ref: plan.state.profile.supervision_ref.clone(),
        resource_profile_ref: plan.state.profile.resource_profile_ref.clone(),
        fabric_binding_refs: plan.port_binding_refs.clone(),
    }
}

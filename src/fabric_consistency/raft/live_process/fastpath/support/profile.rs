//! The acceleration each child runs: one experimental descriptor bound to its own live replica's
//! group, voters, placement, and engine, admitted through the service-profile admission under the
//! loopback harness selection (operator decision D1), or the same descriptor disabled. Also the
//! client operations the scripts submit, the fixed fast route, and the supervision policy.

#![cfg(test)]

type Descriptor = molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor;
type Decision = molten_fastpath_core::acceleration::compose::AccelerationDecision;
type Contract = molten_fastpath_core::acceleration::charter::ConflictClassifierContract;
type Operation = molten_fastpath_core::quorate::OperationIdentity;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;
type Submission = crate::fabric_consistency::fastpath::shell::FastPathOperation;
type State = crate::fabric_consistency::raft::ReplicaState;
type Blueprint = molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor;

const APPLICATION_SCHEMA: &str = "molten-kv-application-v1";
const GENERATION: u64 = 1;
const EXTENSION_GENERATION: u64 = 1;
const ENGINE_EPOCH: u64 = 1;
const RESOURCE_BOUND: u32 = 4;
const GROUP_REF: &str = "group:live-raft-fastpath";

/// The command schema every scripted command binds: the one the live-cluster application admits.
pub(in super::super) fn command_schema() -> String {
    super::super::super::super::tests::test_ref("live-cluster-command-schema")
}

fn contract() -> Contract {
    Contract {
        contract_ref: "molten-kv-conflict-contract-v1".to_owned(),
        version: molten_fastpath_core::acceleration::charter::CLASSIFIER_CONTRACT_VERSION,
        owner_extension_ref: "molten-kv-extension".to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: command_schema(),
        classifier: molten_fastpath_core::acceleration::charter::ClassifierKind::PointKeyV1,
    }
}

fn capabilities() -> molten_fastpath_core::acceleration::blueprint::CapabilityScope {
    molten_fastpath_core::acceleration::blueprint::CapabilityScope {
        membership: molten_fastpath_core::acceleration::blueprint::MembershipMode::Static,
        fault_model: molten_fastpath_core::acceleration::blueprint::FaultModel::CrashFault,
        leadership_transfer: false,
        interactive_transactions: false,
        cross_group_atomicity: false,
        command_classes: molten_fastpath_core::acceleration::blueprint::supported_command_classes()
            .iter()
            .copied()
            .collect(),
        read_modes: molten_fastpath_core::acceleration::blueprint::supported_read_modes().iter().copied().collect(),
    }
}

fn evidence(voters: usize) -> molten_fastpath_core::acceleration::blueprint::EvidenceRefs {
    let model_profile = if voters == crate::fabric_consistency::raft::FIVE_STATIC_VOTERS {
        crate::fabric_consistency::fastpath::FIVE_REPLICA_PROFILE
    } else {
        crate::fabric_consistency::fastpath::THREE_REPLICA_PROFILE
    };
    molten_fastpath_core::acceleration::blueprint::EvidenceRefs {
        model_profile: model_profile.to_owned(),
        model_run_ref: "blake3:fastpath-hazard-model-run".to_owned(),
        conflict_fixtures_ref: "blake3:kv-conflict-fixtures".to_owned(),
        base_ordering_ref: "blake3:live-raft-ordering-prerequisites".to_owned(),
        base_live_engine_ref: "blake3:live-raft-distinct-process-validation".to_owned(),
        simulation_ref: Some("blake3:acceleration-simulation".to_owned()),
    }
}

/// The enabled experimental descriptor over the live engine, voters, and placement of `state`,
/// under the loopback harness selection on the loopback experimental environment.
pub(in super::super) fn descriptor(state: &State) -> crate::failures::Result<Descriptor> {
    let voters = state.membership.voter_count().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("fast-path child replica has no admitted static voter count")
    })?;
    let decision = crate::fabric_consistency::raft::production_admission_decision_for(voters)?;
    let implementation = crate::fabric_consistency::raft::voter_count_implementation_profile(voters).to_owned();
    let replicas: std::collections::BTreeSet<String> = state.membership.voters.iter().cloned().collect();
    let fanout = u32::try_from(replicas.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path child voter count exceeds its bound"))?;
    Ok(Blueprint {
        schema: molten_fastpath_core::acceleration::blueprint::ACCELERATION_DESCRIPTOR_SCHEMA.to_owned(),
        identity: molten_fastpath_core::acceleration::blueprint::ProfileIdentity {
            acceleration_id: "molten-fastpath-acceleration".to_owned(),
            version: 1,
        },
        generation: GENERATION,
        base: molten_fastpath_core::acceleration::blueprint::BaseEngineIdentity {
            algorithm_profile: molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_ALGORITHM_PROFILE.to_owned(),
            implementation_profile: implementation.clone(),
            implementation_ref: decision.descriptor_ref,
        },
        compatibility_cohort_ref: "live-raft-static-v1-acceleration-cohort-v1".to_owned(),
        conflict_contract: contract(),
        quorum_recovery: molten_fastpath_core::acceleration::blueprint::QuorumRecoveryPolicy {
            same_view_superquorum: true,
            all_active_proposer_promises: true,
            independent_acceleration_view: true,
            recovery_marker_via_base_log: true,
            recovery_before_new_view: true,
        },
        capabilities: capabilities(),
        evidence: evidence(replicas.len()),
        topology: molten_fastpath_core::acceleration::blueprint::TopologyScope {
            replicas,
            placement_ref: state.profile.placement_ref.clone(),
        },
        environment: molten_fastpath_core::acceleration::blueprint::EnvironmentScope {
            environment_ref: molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT.to_owned(),
            selection: crate::fabric_consistency::fastpath::SelectionMode::ExperimentalLoopbackHarness,
        },
        resources: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope {
            max_inflight_fast_attempts: RESOURCE_BOUND,
            max_recovery_set: RESOURCE_BOUND,
            max_fanout_per_attempt: fanout,
        },
        routing_profile_ref: "original-only-routing-v1".to_owned(),
        enablement: molten_fastpath_core::acceleration::blueprint::EnablementPosture::Enabled,
        fallback: molten_fastpath_core::acceleration::blueprint::FallbackPolicy::OriginalPath {
            base_implementation_profile: implementation,
        },
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
        claim_profile: molten_fastpath_core::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM.to_owned(),
        non_claims: molten_fastpath_core::acceleration::blueprint::required_non_claims()
            .iter()
            .map(|claim| (*claim).to_owned())
            .collect(),
    })
}

/// The service profile declaring the replica that runs `state` under `descriptor`.
fn service_profile(
    descriptor: &Descriptor,
    state: &State,
) -> molten_fastpath_core::acceleration::compose::berth::ServiceProfile {
    molten_fastpath_core::acceleration::compose::berth::ServiceProfile {
        schema: molten_fastpath_core::acceleration::compose::berth::SERVICE_PROFILE_SCHEMA.to_owned(),
        profile_id: format!("molten-kv-fastpath-{}-replica-service-v1", state.membership.voters.len()),
        group_ref: state.profile.group_binding_ref.clone(),
        selection: molten_fastpath_core::acceleration::compose::berth::ManifestSelection {
            acceleration: descriptor.identity.clone(),
            generation: descriptor.generation,
            source: molten_fastpath_core::acceleration::compose::berth::SelectionSource::GroupManifest,
        },
        replica: crate::fabric_consistency::fastpath::shell::replica_binding(descriptor, state),
        denied: molten_fastpath_core::acceleration::compose::berth::denied_capabilities().iter().copied().collect(),
    }
}

/// Service admission of `descriptor` beside the replica that runs `state`, through the registered
/// base production-admission port.
pub(in super::super) fn admit(descriptor: &Descriptor, state: &State) -> Decision {
    let group = molten_fastpath_core::acceleration::compose::GroupObservation {
        base: molten_fastpath_core::acceleration::compose::BaseEngineObservation {
            identity: descriptor.base.clone(),
            live_engine: true,
            ordering: crate::fabric_consistency::fastpath::BaseOrderingPrerequisites {
                receive_order_preserved: true,
                proposal_order_preserved: true,
                execution_order_preserved: true,
                acknowledgement_waits_for_proposal_evidence: false,
            },
            ordering_evidence_ref: descriptor.evidence.base_ordering_ref.clone(),
        },
        membership: state.membership.voters.iter().cloned().collect(),
        application_schema_ref: descriptor.conflict_contract.application_schema_ref.clone(),
        command_schema_ref: descriptor.conflict_contract.command_schema_ref.clone(),
        environment_ref: descriptor.environment.environment_ref.clone(),
    };
    let catalog = [molten_fastpath_core::acceleration::compose::CatalogEntry {
        identity: descriptor.identity.clone(),
        current_generation: descriptor.generation,
    }];
    let profile = service_profile(descriptor, state);
    let running = crate::fabric_consistency::fastpath::shell::replica_binding(descriptor, state);
    let input = molten_fastpath_core::acceleration::compose::berth::ServiceAdmissionInput {
        profile: &profile,
        descriptor,
        running: &running,
        group: &group,
        catalog: &catalog,
    };
    molten_fastpath_core::acceleration::compose::berth::admit_service(
        &input,
        &crate::fabric_consistency::fastpath::RegisteredBaseProduction,
    )
}

/// The decision and descriptor a child starts its service under: the admitted loopback harness,
/// or the same descriptor disabled, which composite admission turns into a fallback to base.
pub(in super::super) fn decision(state: &State, is_enabled: bool) -> crate::failures::Result<(Decision, Descriptor)> {
    let mut descriptor = descriptor(state)?;
    if !is_enabled {
        descriptor.enablement = molten_fastpath_core::acceleration::blueprint::EnablementPosture::Disabled;
    }
    let decision = admit(&descriptor, state);
    let is_expected = match &decision {
        Decision::Admitted(_) => is_enabled,
        Decision::FallbackToBase(_) => !is_enabled,
        Decision::BaseOnly | Decision::Denied(_) => false,
    };
    if !is_expected {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "fast-path child admission did not resolve as scripted: {decision:?}"
        )));
    }
    Ok((decision, descriptor))
}

/// The scripted operation `sequence` of `session`.
pub(in super::super) fn operation(session: &str, sequence: u64) -> Operation {
    Operation {
        command_ref: super::super::super::super::tests::test_ref(&format!("fastpath-live-command-{session}-{sequence}")),
        session_ref: session.to_owned(),
        session_sequence: sequence,
        group_ref: GROUP_REF.to_owned(),
        extension_generation: EXTENSION_GENERATION,
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        policy_ref: "policy-v1".to_owned(),
        authority_ref: "authority-v1".to_owned(),
        resource_ref: "resources-v1".to_owned(),
        engine_epoch: ENGINE_EPOCH,
    }
}

/// A point-key put of `key` for `operation`.
pub(in super::super) fn put(operation: &Operation, key: &str) -> Command {
    Command {
        command_ref: operation.command_ref.clone(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: command_schema(),
        shape: molten_fastpath_core::commute::CommandShape::Put {
            key: key.to_owned(),
            value_ref: format!("value-of-{}-{}", operation.session_ref, operation.session_sequence),
        },
    }
}

/// The client submission of a put of `key` as operation `sequence` of `session`, under the
/// replica's current fencing epoch.
pub(in super::super) fn submission(state: &State, session: &str, sequence: u64, key: &str) -> Submission {
    let operation = operation(session, sequence);
    Submission {
        command: put(&operation, key),
        operation,
        fencing_epoch: state.profile.fencing_epoch,
    }
}

/// The request ref the shell and the base log use for operation `sequence` of `session`.
pub(in super::super) fn request_ref(session: &str, sequence: u64) -> String {
    crate::fabric_consistency::fastpath::shell::request_ref(&operation(session, sequence))
        .expect("canonical fast-path request ref")
}

/// The base proposal the original path makes for `submission`, exactly as an inactive service
/// would make it.
pub(in super::super) fn base_proposal(
    submission: &Submission,
) -> crate::failures::Result<crate::fabric_consistency::fastpath::shell::BaseProposal> {
    Ok(crate::fabric_consistency::fastpath::shell::BaseProposal {
        request_ref: crate::fabric_consistency::fastpath::shell::request_ref(&submission.operation)?,
        command_ref: submission.operation.command_ref.clone(),
        command_schema_ref: submission.command.command_schema_ref.clone(),
    })
}

/// A route that attempts the fast path for every acknowledged command, so each scenario decides
/// fast or original by its acknowledgements alone, never by measured telemetry.
#[derive(Debug, Clone, Copy, Default)]
pub(in super::super) struct FastRoute;

impl crate::fabric_consistency::fastpath::shell::FastPathRouter for FastRoute {
    fn route(
        &mut self,
        _availability: molten_fastpath_core::acceleration::compose::PathAvailability,
    ) -> molten_fastpath_core::acceleration::helm::RouteDecision {
        molten_fastpath_core::acceleration::helm::RouteDecision {
            choice: molten_fastpath_core::acceleration::helm::RouteChoice::FastAttempt,
            reason: molten_fastpath_core::acceleration::helm::RouteReason::WithinPolicy,
        }
    }

    fn observe(&mut self, _tick: u64, _observations: &[molten_fastpath_core::acceleration::helm::gauge::Observation]) {}
}

/// The supervision policy every child runs under; no scenario fails the shell on purpose, so a
/// restart or exhausted budget shows up as a non-running phase the scenarios refuse.
pub(in super::super) fn policy() -> crate::fabric_consistency::fastpath::shell::SupervisionPolicy {
    crate::fabric_consistency::fastpath::shell::SupervisionPolicy {
        max_restarts: 2,
        restart_window: std::time::Duration::from_secs(60),
        initial_backoff: std::time::Duration::from_millis(100),
        max_backoff: std::time::Duration::from_secs(1),
        backoff_multiplier: 2,
        drain_timeout: std::time::Duration::from_secs(1),
    }
}

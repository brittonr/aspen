//! Fixtures of the supervised shell: a scripted time port, the supervision policy under test, the
//! three- and five-replica service profiles bound to the live Raft group they run beside, and
//! service admission against that group.

type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Binding = molten_fastpath_core::acceleration::compose::berth::ReplicaBinding;
type Service = molten_fastpath_core::acceleration::compose::berth::ServiceProfile;
type Group = crate::fabric_consistency::Group;
type State = crate::fabric_consistency::raft::ReplicaState;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Operation = crate::fabric_consistency::fastpath::shell::FastPathOperation;
pub(in super::super) type Ports = crate::fabric_consistency::fastpath::shell::FastPathBindings<
    super::super::cluster::ports::Recording,
    super::super::FixedRoute,
    super::super::Fifo,
>;
pub(in super::super) type Supervisor<F> = crate::fabric_consistency::fastpath::shell::FastPathOverseer<
    super::super::cluster::ports::Recording,
    super::super::FixedRoute,
    super::super::Fifo,
    F,
>;

pub(in super::super) const BACKOFF: std::time::Duration = std::time::Duration::from_millis(100);
pub(in super::super) const RESTART_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
pub(in super::super) const DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
pub(in super::super) const MAX_RESTARTS: u32 = 2;
const MAX_BACKOFF: std::time::Duration = std::time::Duration::from_millis(400);
const MAX_TICKS: usize = 16;

thread_local! {
    static ORIGIN: std::time::Instant = std::time::Instant::now();
    static ELAPSED: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
}

/// This test thread's scripted time port: it moves only when the test advances it.
pub(in super::super) fn scripted_clock() -> std::time::Instant {
    ORIGIN.with(|origin| *origin) + ELAPSED.with(std::cell::Cell::get)
}

pub(in super::super) fn advance(by: std::time::Duration) {
    ELAPSED.with(|elapsed| elapsed.set(elapsed.get() + by));
}

pub(in super::super) fn policy() -> crate::fabric_consistency::fastpath::shell::RestartLimits {
    crate::fabric_consistency::fastpath::shell::RestartLimits {
        max_restarts: MAX_RESTARTS,
        restart_window: RESTART_WINDOW,
        initial_backoff: BACKOFF,
        max_backoff: MAX_BACKOFF,
        backoff_multiplier: 2,
        drain_timeout: DRAIN_TIMEOUT,
    }
}

/// The static voter count of a service profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Size {
    Three,
    Five,
}

impl Size {
    pub(in super::super) fn group(self) -> Group {
        match self {
            Self::Three => crate::fabric_consistency::raft::tests::active_group(),
            Self::Five => crate::fabric_consistency::raft::tests::five_voter_group(),
        }
    }

    /// The started state of the group's node A.
    pub(in super::super) fn state(self) -> State {
        crate::fabric_consistency::raft::tests::started_state(&self.group(), super::super::cluster::LEADER)
    }

    fn model_profile(self) -> &'static str {
        match self {
            Self::Three => crate::fabric_consistency::fastpath::THREE_REPLICA_PROFILE,
            Self::Five => crate::fabric_consistency::fastpath::FIVE_REPLICA_PROFILE,
        }
    }
}

/// The experimental descriptor of a `size` service over its group's live Raft engine, voters,
/// and placement, with the shell tests' conflict contract.
pub(in super::super) fn descriptor(size: Size, selection: Mode, environment: &str) -> Descriptor {
    let state = size.state();
    let voters = state.membership.voter_count().expect("an admitted static voter count");
    let decision = crate::fabric_consistency::raft::production_admission_decision_for(voters).expect("decision");
    let implementation = crate::fabric_consistency::raft::voter_count_implementation_profile(voters).to_owned();
    let replicas: std::collections::BTreeSet<String> = state.membership.voters.iter().cloned().collect();
    let mut descriptor = super::super::super::fixtures::descriptor(&decision.descriptor_ref, selection);
    descriptor.base.implementation_profile.clone_from(&implementation);
    descriptor.fallback = molten_fastpath_core::acceleration::blueprint::FallbackPolicy::OriginalPath {
        base_implementation_profile: implementation,
    };
    descriptor.conflict_contract = super::super::contract();
    descriptor.environment.environment_ref = environment.to_owned();
    descriptor.evidence.model_profile = size.model_profile().to_owned();
    descriptor.resources.max_fanout_per_attempt = u32::try_from(replicas.len()).expect("voter count");
    descriptor.topology = molten_fastpath_core::acceleration::blueprint::TopologyScope {
        replicas,
        placement_ref: state.profile.placement_ref,
    };
    debug_assert!(!descriptor.topology.replicas.is_empty());
    debug_assert!(!descriptor.environment.environment_ref.is_empty());
    descriptor
}

/// The service profile of `descriptor`, declaring the replica that runs `state`.
pub(in super::super) fn service_profile(descriptor: &Descriptor, state: &State) -> Service {
    Service {
        schema: molten_fastpath_core::acceleration::compose::berth::SERVICE_PROFILE_SCHEMA.to_owned(),
        profile_id: format!("molten-kv-fastpath-{}-replica-service-v1", state.membership.voters.len()),
        group_ref: state.profile.group_binding_ref.clone(),
        selection: molten_fastpath_core::acceleration::compose::berth::ManifestSelection {
            acceleration: descriptor.identity.clone(),
            generation: descriptor.generation,
            source: molten_fastpath_core::acceleration::compose::berth::SelectionSource::GroupManifest,
        },
        replica: running(descriptor, state),
        denied: molten_fastpath_core::acceleration::compose::berth::denied_capabilities().iter().copied().collect(),
    }
}

/// The binding of the replica that runs `state`, as the shell reads it.
pub(in super::super) fn running(descriptor: &Descriptor, state: &State) -> Binding {
    crate::fabric_consistency::fastpath::shell::replica_binding(descriptor, state)
}

/// Service admission of `profile` over `descriptor` against the replica that runs `state`.
pub(in super::super) fn admit(profile: &Service, descriptor: &Descriptor, state: &State) -> Decision {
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
    let running = running(descriptor, state);
    let input = molten_fastpath_core::acceleration::compose::berth::ServiceAdmissionInput {
        profile,
        descriptor,
        running: &running,
        group: &group,
        catalog: &catalog,
    };
    debug_assert!(!group.membership.is_empty());
    debug_assert_eq!(catalog.len(), 1);
    molten_fastpath_core::acceleration::compose::berth::admit_service(
        &input,
        &crate::fabric_consistency::fastpath::RegisteredBaseProduction,
    )
}

/// The service admission of the unmodified profile of `descriptor` beside `state`.
pub(in super::super) fn admit_descriptor(descriptor: &Descriptor, state: &State) -> Decision {
    admit(&service_profile(descriptor, state), descriptor, state)
}

pub(in super::super) struct PutSpec<'a> {
    pub(in super::super) session: &'a str,
    pub(in super::super) sequence: u64,
    pub(in super::super) key: &'a str,
}

/// One client put of `spec.key` under the replica's current fencing epoch.
pub(in super::super) fn submission(state: &State, spec: PutSpec<'_>) -> Operation {
    let operation = super::super::operation(spec.session, spec.sequence);
    Operation {
        command: super::super::put(&operation, spec.key),
        operation,
        fencing_epoch: state.profile.fencing_epoch,
    }
}

/// Start a supervised service beside `cluster`'s leader; every restart binds fresh ports on the
/// same storage and wire, read on the scripted time port.
pub(in super::super) fn supervise<'a>(
    decision: &Decision,
    descriptor: &'a Descriptor,
    cluster: &super::super::cluster::ReplicaSet,
    bound: (&'a super::super::cluster::Storage, &'a super::super::cluster::ports::Recording),
) -> Supervisor<impl FnMut() -> crate::failures::Result<Ports> + 'a> {
    let factory = move || {
        Ok(super::super::cluster::ports(
            descriptor.clone(),
            bound,
            super::super::FixedRoute::fast(),
            scripted_clock,
        ))
    };
    crate::fabric_consistency::fastpath::shell::FastPathOverseer::start(decision, &cluster.leader, policy(), factory)
        .expect("supervised fast-path start")
}

/// Submit `operation` through the supervisor and tick it beside the cluster until it resolves.
pub(in super::super) async fn submit<F>(
    supervisor: &mut Supervisor<F>,
    cluster: &mut super::super::cluster::ReplicaSet,
    operation: Operation,
) -> Outcome
where
    F: FnMut() -> crate::failures::Result<Ports>,
{
    let pending = pend(supervisor, operation);
    for _ in 0..MAX_TICKS {
        tokio::task::yield_now().await;
        if pending.is_finished() {
            break;
        }
        let _phase = supervisor.tick(&mut cluster.leader).await;
        cluster.route().await;
    }
    assert!(pending.is_finished(), "the submission must resolve");
    pending.await.expect("submission task")
}

/// Hand `operation` to the supervisor's client without driving it.
pub(in super::super) fn pend<F>(supervisor: &Supervisor<F>, operation: Operation) -> tokio::task::JoinHandle<Outcome>
where F: FnMut() -> crate::failures::Result<Ports> {
    let client = supervisor.client();
    tokio::spawn(async move { client.submit(operation).await })
}

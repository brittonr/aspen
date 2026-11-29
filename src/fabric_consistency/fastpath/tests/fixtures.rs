//! One exact experimental three-replica acceleration over the registered live Raft engine, the
//! running group it matches, and the composite admission call, for the shell port tests.

use molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionPort;

type Blueprint = molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor;
type BaseIdentity = molten_fastpath_core::acceleration::blueprint::BaseEngineIdentity;
type ProfileIdentity = molten_fastpath_core::acceleration::blueprint::ProfileIdentity;
type CapabilityScope = molten_fastpath_core::acceleration::blueprint::CapabilityScope;
type EvidenceRefs = molten_fastpath_core::acceleration::blueprint::EvidenceRefs;
type Contract = molten_fastpath_core::acceleration::charter::ConflictClassifierContract;
type Group = molten_fastpath_core::acceleration::compose::GroupObservation;
type Decision = molten_fastpath_core::acceleration::compose::AccelerationDecision;
type Replicas = std::collections::BTreeSet<String>;

/// The declared environment the synthetic decision and the descriptor share.
pub(super) const ENVIRONMENT: &str = "synthetic-production-environment";
const GENERATION: u64 = 1;
const REPLICAS: usize = 3;
const ORDERING_EVIDENCE: &str = "blake3:live-raft-ordering-prerequisites";
const APPLICATION_SCHEMA: &str = "molten-kv-application-v1";
const COMMAND_SCHEMA: &str = "molten-kv-command-v1";
const RESOURCE_BOUND: u32 = 4;

fn identity() -> ProfileIdentity {
    ProfileIdentity {
        acceleration_id: "molten-fastpath-acceleration".to_owned(),
        version: 1,
    }
}

/// The registered live Raft engine, pinned to the registry descriptor its decision names.
pub(super) fn base_identity(implementation_ref: &str) -> BaseIdentity {
    BaseIdentity {
        algorithm_profile: molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_ALGORITHM_PROFILE.to_owned(),
        implementation_profile: molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_IMPLEMENTATION_PROFILE
            .to_owned(),
        implementation_ref: implementation_ref.to_owned(),
    }
}

fn replicas() -> Replicas {
    (0..REPLICAS).map(|index| format!("node-{index}")).collect()
}

fn capabilities() -> CapabilityScope {
    CapabilityScope {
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

fn evidence() -> EvidenceRefs {
    EvidenceRefs {
        model_profile: super::super::THREE_REPLICA_PROFILE.to_owned(),
        model_run_ref: "blake3:fastpath-hazard-model-run".to_owned(),
        conflict_fixtures_ref: "blake3:kv-conflict-fixtures".to_owned(),
        base_ordering_ref: ORDERING_EVIDENCE.to_owned(),
        base_live_engine_ref: "blake3:live-raft-three-process-validation".to_owned(),
        simulation_ref: Some("blake3:acceleration-simulation".to_owned()),
    }
}

fn contract() -> Contract {
    Contract {
        contract_ref: "molten-kv-conflict-contract-v1".to_owned(),
        version: molten_fastpath_core::acceleration::charter::CLASSIFIER_CONTRACT_VERSION,
        owner_extension_ref: "molten-kv-extension".to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        classifier: molten_fastpath_core::acceleration::charter::ClassifierKind::PointKeyV1,
    }
}

/// An enabled, explicitly selected composite whose only open question is its selection mode.
pub(super) fn descriptor(implementation_ref: &str, selection: super::super::SelectionMode) -> Blueprint {
    Blueprint {
        schema: molten_fastpath_core::acceleration::blueprint::ACCELERATION_DESCRIPTOR_SCHEMA.to_owned(),
        identity: identity(),
        generation: GENERATION,
        base: base_identity(implementation_ref),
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
        topology: molten_fastpath_core::acceleration::blueprint::TopologyScope {
            replicas: replicas(),
            placement_ref: "static-placement-v1".to_owned(),
        },
        environment: molten_fastpath_core::acceleration::blueprint::EnvironmentScope {
            environment_ref: ENVIRONMENT.to_owned(),
            selection,
        },
        resources: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope {
            max_inflight_fast_attempts: RESOURCE_BOUND,
            max_recovery_set: RESOURCE_BOUND,
            max_fanout_per_attempt: RESOURCE_BOUND,
        },
        routing_profile_ref: "original-only-routing-v1".to_owned(),
        evidence: evidence(),
        enablement: molten_fastpath_core::acceleration::blueprint::EnablementPosture::Enabled,
        fallback: molten_fastpath_core::acceleration::blueprint::FallbackPolicy::OriginalPath {
            base_implementation_profile:
                molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_IMPLEMENTATION_PROFILE.to_owned(),
        },
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
        claim_profile: molten_fastpath_core::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM.to_owned(),
        non_claims: molten_fastpath_core::acceleration::blueprint::required_non_claims()
            .iter()
            .map(|claim| (*claim).to_owned())
            .collect(),
    }
}

/// The running group `descriptor` describes: its base engine, replicas, and declared environment,
/// so a descriptor moved to another environment or membership still meets a matching group.
fn group(descriptor: &Blueprint) -> Group {
    Group {
        base: molten_fastpath_core::acceleration::compose::BaseEngineObservation {
            identity: descriptor.base.clone(),
            live_engine: true,
            ordering: super::super::BaseOrderingPrerequisites {
                receive_order_preserved: true,
                proposal_order_preserved: true,
                execution_order_preserved: true,
                acknowledgement_waits_for_proposal_evidence: false,
            },
            ordering_evidence_ref: ORDERING_EVIDENCE.to_owned(),
        },
        membership: descriptor.topology.replicas.clone(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        environment_ref: descriptor.environment.environment_ref.clone(),
    }
}

/// Admit `descriptor`, explicitly selected, against its matching group through `production`.
pub(super) fn admit<P: BaseProductionAdmissionPort>(descriptor: &Blueprint, production: &P) -> Decision {
    let group = group(descriptor);
    let catalog = [molten_fastpath_core::acceleration::compose::CatalogEntry {
        identity: identity(),
        current_generation: GENERATION,
    }];
    let input = molten_fastpath_core::acceleration::compose::AdmissionInput {
        selection: molten_fastpath_core::acceleration::compose::GroupSelection::Explicit(descriptor),
        group: &group,
        catalog: &catalog,
    };
    molten_fastpath_core::acceleration::compose::admit_acceleration(&input, production)
}

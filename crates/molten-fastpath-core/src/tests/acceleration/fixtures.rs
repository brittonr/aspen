//! Shared acceleration fixtures: the exact experimental composite of the live Raft base engine
//! with three or five static replicas, the running group it matches, and its conflict contract.

pub(super) const ENVIRONMENT: &str = "loopback-experimental-v1";
pub(super) const GENERATION: u64 = 2;
const ACCELERATION_ID: &str = "molten-fastpath-acceleration";
const ACCELERATION_VERSION: u32 = 1;
const ORDERING_EVIDENCE: &str = "blake3:live-raft-ordering-prerequisites";
const IMPLEMENTATION_REF: &str = "blake3:live-raft-static-v1-implementation";
const APPLICATION_SCHEMA: &str = "molten-kv-application-v1";
const COMMAND_SCHEMA: &str = "molten-kv-command-v1";
const INFLIGHT_BOUND: u32 = 4;
const RECOVERY_SET_BOUND: u32 = 16;
const FANOUT_BOUND: u32 = 5;

type Blueprint = crate::acceleration::blueprint::AccelerationDescriptor;
type Group = crate::acceleration::compose::GroupObservation;
type Command = crate::acceleration::charter::BoundCommand;

pub(super) fn base_identity() -> crate::acceleration::blueprint::BaseEngineIdentity {
    base_identity_for(crate::tests::support::THREE_NODES)
}

/// The exact live base a group of `node_count` static voters runs.
pub(super) fn base_identity_for(node_count: usize) -> crate::acceleration::blueprint::BaseEngineIdentity {
    crate::acceleration::blueprint::BaseEngineIdentity {
        algorithm_profile: crate::acceleration::blueprint::LIVE_RAFT_ALGORITHM_PROFILE.to_owned(),
        implementation_profile: base_profile(node_count).to_owned(),
        implementation_ref: IMPLEMENTATION_REF.to_owned(),
    }
}

pub(super) fn base_profile(node_count: usize) -> &'static str {
    crate::acceleration::blueprint::live_raft_implementation_profile(&replicas(node_count))
        .expect("live base voter count")
}

pub(super) fn identity() -> crate::acceleration::blueprint::ProfileIdentity {
    crate::acceleration::blueprint::ProfileIdentity {
        acceleration_id: ACCELERATION_ID.to_owned(),
        version: ACCELERATION_VERSION,
    }
}

pub(super) fn contract() -> crate::acceleration::charter::ConflictClassifierContract {
    crate::acceleration::charter::ConflictClassifierContract {
        contract_ref: "molten-kv-conflict-contract-v1".to_owned(),
        version: crate::acceleration::charter::CLASSIFIER_CONTRACT_VERSION,
        owner_extension_ref: "molten-kv-extension".to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        classifier: crate::acceleration::charter::ClassifierKind::PointKeyV1,
    }
}

pub(super) fn command(command_ref: &str, shape: crate::commute::CommandShape) -> Command {
    Command {
        command_ref: command_ref.to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        shape,
    }
}

pub(super) fn put(key: &str) -> Command {
    command(&alloc::format!("put-{key}"), crate::commute::CommandShape::Put {
        key: key.to_owned(),
        value_ref: "value".to_owned(),
    })
}

pub(super) fn get(key: &str) -> Command {
    command(&alloc::format!("get-{key}"), crate::commute::CommandShape::Get { key: key.to_owned() })
}

pub(super) fn inflight_bound() -> u32 {
    INFLIGHT_BOUND
}

fn replicas(node_count: usize) -> alloc::collections::BTreeSet<alloc::string::String> {
    (0..node_count).map(crate::tests::support::replica).collect()
}

fn model_profile(node_count: usize) -> &'static str {
    if node_count == crate::tests::support::THREE_NODES {
        crate::envelope::THREE_REPLICA_PROFILE
    } else {
        crate::envelope::FIVE_REPLICA_PROFILE
    }
}

fn capabilities() -> crate::acceleration::blueprint::CapabilityScope {
    crate::acceleration::blueprint::CapabilityScope {
        membership: crate::acceleration::blueprint::MembershipMode::Static,
        fault_model: crate::acceleration::blueprint::FaultModel::CrashFault,
        leadership_transfer: false,
        interactive_transactions: false,
        cross_group_atomicity: false,
        command_classes: crate::acceleration::blueprint::supported_command_classes().iter().copied().collect(),
        read_modes: crate::acceleration::blueprint::supported_read_modes().iter().copied().collect(),
    }
}

fn evidence(node_count: usize) -> crate::acceleration::blueprint::EvidenceRefs {
    crate::acceleration::blueprint::EvidenceRefs {
        model_profile: model_profile(node_count).to_owned(),
        model_run_ref: "blake3:fastpath-hazard-model-run".to_owned(),
        conflict_fixtures_ref: "blake3:kv-conflict-fixtures".to_owned(),
        base_ordering_ref: ORDERING_EVIDENCE.to_owned(),
        base_live_engine_ref: "blake3:live-raft-three-process-validation".to_owned(),
        simulation_ref: None,
    }
}

/// The exact experimental composite: enabled, explicitly selected, deterministic simulation.
pub(super) fn descriptor(node_count: usize) -> Blueprint {
    Blueprint {
        schema: crate::acceleration::blueprint::ACCELERATION_DESCRIPTOR_SCHEMA.to_owned(),
        identity: identity(),
        generation: GENERATION,
        base: base_identity_for(node_count),
        compatibility_cohort_ref: "live-raft-static-v1-acceleration-cohort-v1".to_owned(),
        conflict_contract: contract(),
        quorum_recovery: crate::acceleration::blueprint::QuorumRecoveryPolicy {
            same_view_superquorum: true,
            all_active_proposer_promises: true,
            independent_acceleration_view: true,
            recovery_marker_via_base_log: true,
            recovery_before_new_view: true,
        },
        capabilities: capabilities(),
        topology: crate::acceleration::blueprint::TopologyScope {
            replicas: replicas(node_count),
            placement_ref: "static-placement-v1".to_owned(),
        },
        environment: crate::acceleration::blueprint::EnvironmentScope {
            environment_ref: ENVIRONMENT.to_owned(),
            selection: crate::envelope::SelectionMode::DeterministicSimulation,
        },
        resources: crate::acceleration::blueprint::ResourceEnvelope {
            max_inflight_fast_attempts: INFLIGHT_BOUND,
            max_recovery_set: RECOVERY_SET_BOUND,
            max_fanout_per_attempt: FANOUT_BOUND,
        },
        routing_profile_ref: "original-only-routing-v1".to_owned(),
        evidence: evidence(node_count),
        enablement: crate::acceleration::blueprint::EnablementPosture::Enabled,
        fallback: crate::acceleration::blueprint::FallbackPolicy::OriginalPath {
            base_implementation_profile: base_profile(node_count).to_owned(),
        },
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
        claim_profile: crate::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM.to_owned(),
        non_claims: crate::tests::support::strings(crate::acceleration::blueprint::required_non_claims()),
    }
}

pub(super) fn group(node_count: usize) -> Group {
    Group {
        base: crate::acceleration::compose::BaseEngineObservation {
            identity: base_identity_for(node_count),
            live_engine: true,
            ordering: crate::envelope::BaseOrderingPrerequisites {
                receive_order_preserved: true,
                proposal_order_preserved: true,
                execution_order_preserved: true,
                acknowledgement_waits_for_proposal_evidence: false,
            },
            ordering_evidence_ref: ORDERING_EVIDENCE.to_owned(),
        },
        membership: replicas(node_count),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        environment_ref: ENVIRONMENT.to_owned(),
    }
}

pub(super) fn catalog() -> alloc::vec::Vec<crate::acceleration::compose::CatalogEntry> {
    alloc::vec![crate::acceleration::compose::CatalogEntry {
        identity: identity(),
        current_generation: GENERATION,
    }]
}

/// Admit a descriptor under `selection` against a group, with the given base production port.
pub(super) fn admit_selected<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    selection: crate::acceleration::compose::GroupSelection<'_>,
    group: &Group,
    production: &P,
) -> crate::acceleration::compose::AccelerationDecision {
    let catalog = catalog();
    let input = crate::acceleration::compose::AdmissionInput {
        selection,
        group,
        catalog: &catalog,
    };
    crate::acceleration::compose::admit_acceleration(&input, production)
}

/// Admit an explicitly selected descriptor against a group, with no production receipt.
pub(super) fn admit(descriptor: &Blueprint, group: &Group) -> crate::acceleration::compose::AccelerationDecision {
    admit_selected(
        crate::acceleration::compose::GroupSelection::Explicit(descriptor),
        group,
        &crate::acceleration::warrant::UnreceiptedBaseProduction,
    )
}

/// The issues of one explicitly selected descriptor against the matching three-replica group.
pub(super) fn issues_of(descriptor: &Blueprint) -> alloc::vec::Vec<crate::acceleration::compose::CompatibilityIssue> {
    admit(descriptor, &group(crate::tests::support::THREE_NODES)).issues().to_vec()
}

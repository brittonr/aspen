//! The registry consensus group and the register workload every cohort node serves.

pub(in super::super) fn group() -> super::super::super::setup::consensus::Group {
    super::super::super::setup::consensus::Group {
        group_id: "registry-group".into(),
        extension_id: "registry-extension".into(),
        service_id: "registry-service".into(),
        service_generation: 1,
        application_manifest_ref: super::super::support::cohort::reference("application-manifest"),
        engine_algorithm_profile: crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE.into(),
        engine_implementation_profile: crate::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE.into(),
        membership_ref: super::super::support::cohort::reference("membership"),
        config_epoch: 1,
        placement_ref: super::super::support::cohort::reference("placement"),
        fencing_ref: super::super::support::cohort::reference("fencing"),
        fencing_epoch: 1,
        resource_profile_ref: super::super::support::cohort::reference("resources"),
        policy_refs: vec![super::super::support::cohort::reference("consistency-policy")],
        non_claims: vec!["live-startup-does-not-prove-production-consensus".into()],
        max_command_bytes: 65_536,
        max_in_flight_operations: 32,
    }
}

pub(in super::super) fn workload(
    sockets: &[super::super::support::ports::Sockets],
) -> crate::live_reliability::profile::Register {
    crate::live_reliability::profile::Register {
        schema: "molten.live-register-profile.v1".into(),
        group: "registry-group".into(),
        service: "registry-service".into(),
        keys: vec![super::super::support::cohort::OBJECT_KEY.into()],
        initial_value: None,
        values: super::super::support::cohort::VALUES.to_vec(),
        generator_ref: super::super::support::cohort::reference("generator"),
        adapter_ref: super::super::support::cohort::reference("adapter"),
        model_ref: super::super::support::cohort::reference("model"),
        outcome_ref: super::super::support::cohort::reference("outcome"),
        seed: 1,
        read_weight: 1,
        write_weight: 1,
        clients: vec![super::super::support::cohort::CLIENT_PROCESS.into()],
        endpoints: sockets.iter().map(|sockets| sockets.endpoint.to_string()).collect(),
        concurrency: 1,
        operations: 16,
        control_operations: 4,
        consistency_model: "register".into(),
        recovery: crate::live_reliability::profile::RecoveryBounds {
            timeout_ms: 10_000,
            stable_membership_observations: 2,
            require_all_endpoint_reads: true,
        },
        evidence: crate::live_reliability::profile::EvidenceBounds {
            max_attempts_per_operation: 1,
            max_events: 64,
            max_uncertain: 16,
            max_bytes: 1_048_576,
            checker_states: 1000,
            checker_branches: 1000,
            checker_memo_bytes: 1_048_576,
            checker_reductions: 1000,
        },
    }
}

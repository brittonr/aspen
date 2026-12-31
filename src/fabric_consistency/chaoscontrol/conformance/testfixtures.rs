//! Shared bounded fixtures for the conformance fault and safety tests.

#![cfg(test)]

pub(super) fn id(label: &str) -> String {
    crate::codec::canonical_hash(&crate::codec::string(label)).expect("canonical fixture identity")
}

pub(super) fn plan() -> chaoscontrol_smr::SmrWorkloadPlan {
    chaoscontrol_smr::admit_profile(&chaoscontrol_smr::SmrWorkloadProfile {
        schema: chaoscontrol_smr::PROFILE_SCHEMA.into(),
        profile_id: "molten-fault-matrix-control".into(),
        initial_state_ref: id("fault-matrix-initial-state"),
        observation_mode: chaoscontrol_smr::ObservationMode::Lossless,
        bounds: chaoscontrol_smr::WorkloadBounds {
            maximum_commands: 8,
            maximum_command_bytes: 32,
            maximum_clients: 3,
            maximum_concurrency: 3,
            maximum_virtual_progress: 64,
            maximum_trace_events: 64,
            maximum_fault_actions: 8,
            maximum_replay_events: 64,
            maximum_evidence_bytes: 131_072,
            maximum_reduction_attempts: 8,
        },
        liveness: chaoscontrol_smr::LivenessProfile {
            profile_id: "molten-progress-control".into(),
            required_progress: 1,
            virtual_progress_horizon: 64,
        },
    })
    .expect("producer-admitted workload")
}

pub(super) fn digest(plan: &chaoscontrol_smr::SmrWorkloadPlan, index: u64, prior: &str, command: &[u8]) -> String {
    chaoscontrol_smr::chain_transition(&plan.profile_ref, index, prior, command).expect("chain transition")
}

pub(super) struct AppliedSpec<'a> {
    pub participant: &'a str,
    pub index: u64,
    pub event_sequence: u64,
    pub prior: &'a str,
    pub command: &'a [u8],
    pub operation: &'a str,
    pub receipt: &'a str,
}

pub(super) fn applied(
    plan: &chaoscontrol_smr::SmrWorkloadPlan,
    participant: &str,
    index: u64,
    prior: &str,
    command: &[u8],
    operation: &str,
    receipt: &str,
) -> super::safety::AppliedChain {
    applied_at(plan, AppliedSpec {
        participant,
        index,
        event_sequence: index,
        prior,
        command,
        operation,
        receipt,
    })
}

pub(super) fn applied_at(
    plan: &chaoscontrol_smr::SmrWorkloadPlan,
    spec: AppliedSpec<'_>,
) -> super::safety::AppliedChain {
    let digest = digest(plan, spec.index, spec.prior, spec.command);
    super::safety::AppliedChain {
        operation_ref: spec.operation.into(),
        participant_ref: spec.participant.into(),
        command_ref: id(&format!("{}-command", spec.operation)),
        application_receipt_ref: spec.receipt.into(),
        chain: chaoscontrol_smr::ChainObservation {
            event_sequence: spec.event_sequence,
            profile_ref: plan.profile_ref.clone(),
            replica_id: spec.participant.into(),
            command_index: spec.index,
            prior_digest: spec.prior.into(),
            digest: digest.clone(),
            application_state_ref: digest,
        },
    }
}

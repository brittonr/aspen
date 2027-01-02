//! The fixed capability, family, requirement and coverage binding of every
//! scenario.

const POSITIVE: &str = "positive";
const NEGATIVE: &str = "negative";
const REQUEST_BINDING: &str = "molten.testing.capability_context.request_binding";
const SNAPSHOT_RECOVERY: &str = "molten.fabric_durability.snapshot_recovery";
const EXECUTION_UNCERTAINTY: &str = "molten.fabric_execution.uncertainty";
const NATIVE_UNCERTAINTY: &str = "molten.system_extension.native_effect_uncertainty";
const ENDPOINT: &str = "molten.fabric_transport.cross_process_endpoint";
const SESSION: &str = "molten.fabric_transport.cross_process_session";
const REPLAY: &str = "molten.world_replay.execution_boundary";
const RESTORE: &str = "molten.world_snapshot.restore";
const ACTIVATION: &str = "molten.world_branch_authority.activation";
const LIVE_RAFT: &str = "molten.fabric_consistency.live_raft";
const FINAL_VALIDATION: &str = "molten.fabric_consistency.final_validation";
const HARNESS_FAMILY: &str = "harness-simulation";
const DURABLE_FAMILY: &str = "durable-restart-same-process";
const EFFECT_FAMILY: &str = "post-effect-uncertainty-distinct-process";
const TRANSPORT_FAMILY: &str = "frame-and-fencing-distinct-process";
const WORLD_FAMILY: &str = "restore-current-admission-same-process";
const RAFT_FAMILY: &str = "quorum-loss-and-recovery-distinct-process";

#[derive(Clone, Copy)]
struct FamilySpec {
    capability: super::NativeProducer,
    family: &'static str,
    requirement: &'static str,
}

const fn positive(id: &'static str, spec: FamilySpec) -> super::Definition {
    super::Definition {
        id,
        capability: spec.capability,
        family: spec.family,
        requirement: spec.requirement,
        coverage_kind: POSITIVE,
    }
}

const fn negative(id: &'static str, spec: FamilySpec) -> super::Definition {
    super::Definition {
        id,
        capability: spec.capability,
        family: spec.family,
        requirement: spec.requirement,
        coverage_kind: NEGATIVE,
    }
}

const HR: FamilySpec = FamilySpec {
    capability: super::HARNESS,
    family: HARNESS_FAMILY,
    requirement: REQUEST_BINDING,
};
const DU: FamilySpec = FamilySpec {
    capability: super::DURABLE_STATE_RECOVERY,
    family: DURABLE_FAMILY,
    requirement: SNAPSHOT_RECOVERY,
};
const EF_EX: FamilySpec = FamilySpec {
    capability: super::EFFECT_UNCERTAINTY,
    family: EFFECT_FAMILY,
    requirement: EXECUTION_UNCERTAINTY,
};
const EF_NA: FamilySpec = FamilySpec {
    capability: super::EFFECT_UNCERTAINTY,
    family: EFFECT_FAMILY,
    requirement: NATIVE_UNCERTAINTY,
};
const TR_EP: FamilySpec = FamilySpec {
    capability: super::CROSS_PROCESS_TRANSPORT,
    family: TRANSPORT_FAMILY,
    requirement: ENDPOINT,
};
const TR_SE: FamilySpec = FamilySpec {
    capability: super::CROSS_PROCESS_TRANSPORT,
    family: TRANSPORT_FAMILY,
    requirement: SESSION,
};
const WR_RP: FamilySpec = FamilySpec {
    capability: super::WORLD_REPLAY_PROMOTION_RESTORE,
    family: WORLD_FAMILY,
    requirement: REPLAY,
};
const WR_RS: FamilySpec = FamilySpec {
    capability: super::WORLD_REPLAY_PROMOTION_RESTORE,
    family: WORLD_FAMILY,
    requirement: RESTORE,
};
const WR_AC: FamilySpec = FamilySpec {
    capability: super::WORLD_REPLAY_PROMOTION_RESTORE,
    family: WORLD_FAMILY,
    requirement: ACTIVATION,
};
const RF_LV: FamilySpec = FamilySpec {
    capability: super::CONTROL_PLANE_FAILOVER,
    family: RAFT_FAMILY,
    requirement: LIVE_RAFT,
};
const RF_FV: FamilySpec = FamilySpec {
    capability: super::CONTROL_PLANE_FAILOVER,
    family: RAFT_FAMILY,
    requirement: FINAL_VALIDATION,
};

impl super::Scenario {
    pub const fn definition(self) -> super::Definition {
        use super::Scenario::*;
        match self {
            GrantedSend => positive("granted-send", HR),
            DeniedSend => negative("denied-send", HR),
            DurableRestartRecovery => positive("durable-restart-recovery", DU),
            DurableCorruptSnapshotDenied => negative("durable-corrupt-snapshot-denied", DU),
            ExecutionUnknownAfterStart => positive("execution-unknown-after-start", EF_EX),
            ExecutionPreStartDefinite => negative("execution-prestart-definite", EF_EX),
            NativeWorkUnknownAfterEffect => positive("native-work-unknown-after-effect", EF_NA),
            NativeUncertainWorkNotReadmitted => negative("native-uncertain-work-not-readmitted", EF_NA),
            TransportEndpointImport => positive("transport-endpoint-import", TR_EP),
            TransportEndpointTamperDenied => negative("transport-endpoint-tamper-denied", TR_EP),
            TransportSessionAcknowledged => positive("transport-session-acknowledged", TR_SE),
            TransportSessionLostAcknowledgement => negative("transport-session-lost-acknowledgement", TR_SE),
            WorldReplayAdmitted => positive("world-replay-admitted", WR_RP),
            WorldReplayAuthorityDenied => negative("world-replay-authority-denied", WR_RP),
            WorldRestoreCurrentAdmission => positive("world-restore-current-admission", WR_RS),
            WorldRestoreStaleAdmissionDenied => negative("world-restore-stale-admission-denied", WR_RS),
            WorldActivationCurrentFacts => positive("world-activation-current-facts", WR_AC),
            WorldActivationRevokedDenied => negative("world-activation-revoked-denied", WR_AC),
            RaftFailoverCommitSurvives => positive("raft-failover-commit-survives", RF_LV),
            RaftStaleLeaderFenced => negative("raft-stale-leader-fenced", RF_LV),
            RaftFinalQuorumEvidence => positive("raft-final-quorum-evidence", RF_FV),
            RaftFalseQuorumDenied => negative("raft-false-quorum-denied", RF_FV),
        }
    }
}

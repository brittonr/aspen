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

const fn define(
    id: &'static str,
    capability: super::NativeProducer,
    family: &'static str,
    requirement: &'static str,
    coverage_kind: &'static str,
) -> super::Definition {
    super::Definition {
        id,
        capability,
        family,
        requirement,
        coverage_kind,
    }
}

impl super::Scenario {
    pub const fn definition(self) -> super::Definition {
        use super::Scenario::*;
        let (p, n) = (POSITIVE, NEGATIVE);
        let (hr, du, ef, tr, wr, rf) = (
            super::HARNESS,
            super::DURABLE_STATE_RECOVERY,
            super::EFFECT_UNCERTAINTY,
            super::CROSS_PROCESS_TRANSPORT,
            super::WORLD_REPLAY_PROMOTION_RESTORE,
            super::CONTROL_PLANE_FAILOVER,
        );
        let (hf, df, eff, tf, wf, rff) =
            (HARNESS_FAMILY, DURABLE_FAMILY, EFFECT_FAMILY, TRANSPORT_FAMILY, WORLD_FAMILY, RAFT_FAMILY);
        match self {
            GrantedSend => define("granted-send", hr, hf, REQUEST_BINDING, p),
            DeniedSend => define("denied-send", hr, hf, REQUEST_BINDING, n),
            DurableRestartRecovery => define("durable-restart-recovery", du, df, SNAPSHOT_RECOVERY, p),
            DurableCorruptSnapshotDenied => define("durable-corrupt-snapshot-denied", du, df, SNAPSHOT_RECOVERY, n),
            ExecutionUnknownAfterStart => define("execution-unknown-after-start", ef, eff, EXECUTION_UNCERTAINTY, p),
            ExecutionPreStartDefinite => define("execution-prestart-definite", ef, eff, EXECUTION_UNCERTAINTY, n),
            NativeWorkUnknownAfterEffect => define("native-work-unknown-after-effect", ef, eff, NATIVE_UNCERTAINTY, p),
            NativeUncertainWorkNotReadmitted => {
                define("native-uncertain-work-not-readmitted", ef, eff, NATIVE_UNCERTAINTY, n)
            }
            TransportEndpointImport => define("transport-endpoint-import", tr, tf, ENDPOINT, p),
            TransportEndpointTamperDenied => define("transport-endpoint-tamper-denied", tr, tf, ENDPOINT, n),
            TransportSessionAcknowledged => define("transport-session-acknowledged", tr, tf, SESSION, p),
            TransportSessionLostAcknowledgement => define("transport-session-lost-acknowledgement", tr, tf, SESSION, n),
            WorldReplayAdmitted => define("world-replay-admitted", wr, wf, REPLAY, p),
            WorldReplayAuthorityDenied => define("world-replay-authority-denied", wr, wf, REPLAY, n),
            WorldRestoreCurrentAdmission => define("world-restore-current-admission", wr, wf, RESTORE, p),
            WorldRestoreStaleAdmissionDenied => define("world-restore-stale-admission-denied", wr, wf, RESTORE, n),
            WorldActivationCurrentFacts => define("world-activation-current-facts", wr, wf, ACTIVATION, p),
            WorldActivationRevokedDenied => define("world-activation-revoked-denied", wr, wf, ACTIVATION, n),
            RaftFailoverCommitSurvives => define("raft-failover-commit-survives", rf, rff, LIVE_RAFT, p),
            RaftStaleLeaderFenced => define("raft-stale-leader-fenced", rf, rff, LIVE_RAFT, n),
            RaftFinalQuorumEvidence => define("raft-final-quorum-evidence", rf, rff, FINAL_VALIDATION, p),
            RaftFalseQuorumDenied => define("raft-false-quorum-denied", rf, rff, FINAL_VALIDATION, n),
        }
    }
}

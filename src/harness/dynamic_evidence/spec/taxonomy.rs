//! Domain types for all 9 `nixos-vm` and `cross-host` capability families mapped to
//! `config/capability-report/capabilities.json`.

/// Every `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json`.
// r[impl molten.capability_qualification.native_cross_host_producers]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum CapabilityFamilyId {
    DurableRestartNixosVm,
    DurableRestartCrossHost,
    PostEffectUncertaintyNixosVm,
    PostEffectUncertaintyCrossHost,
    FrameAndFencingNixosVm,
    RemoteFrameCrossHost,
    RestoreCurrentAdmissionNixosVm,
    QuorumLossAndRecoveryNixosVm,
    QuorumLossAndRecoveryCrossHost,
}

impl CapabilityFamilyId {
    pub const ALL: [Self; 9] = [
        Self::DurableRestartNixosVm,
        Self::DurableRestartCrossHost,
        Self::PostEffectUncertaintyNixosVm,
        Self::PostEffectUncertaintyCrossHost,
        Self::FrameAndFencingNixosVm,
        Self::RemoteFrameCrossHost,
        Self::RestoreCurrentAdmissionNixosVm,
        Self::QuorumLossAndRecoveryNixosVm,
        Self::QuorumLossAndRecoveryCrossHost,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DurableRestartNixosVm => "durable-restart-nixos-vm",
            Self::DurableRestartCrossHost => "durable-restart-cross-host",
            Self::PostEffectUncertaintyNixosVm => "post-effect-uncertainty-nixos-vm",
            Self::PostEffectUncertaintyCrossHost => "post-effect-uncertainty-cross-host",
            Self::FrameAndFencingNixosVm => "frame-and-fencing-nixos-vm",
            Self::RemoteFrameCrossHost => "remote-frame-cross-host",
            Self::RestoreCurrentAdmissionNixosVm => "restore-current-admission-nixos-vm",
            Self::QuorumLossAndRecoveryNixosVm => "quorum-loss-and-recovery-nixos-vm",
            Self::QuorumLossAndRecoveryCrossHost => "quorum-loss-and-recovery-cross-host",
        }
    }

    pub const fn capability_id(self) -> &'static str {
        match self {
            Self::DurableRestartNixosVm | Self::DurableRestartCrossHost => "durable-state-recovery",
            Self::PostEffectUncertaintyNixosVm | Self::PostEffectUncertaintyCrossHost => "effect-uncertainty",
            Self::FrameAndFencingNixosVm => "cross-process-transport",
            Self::RemoteFrameCrossHost => "cross-host-transport",
            Self::RestoreCurrentAdmissionNixosVm => "world-replay-promotion-restore",
            Self::QuorumLossAndRecoveryNixosVm | Self::QuorumLossAndRecoveryCrossHost => "control-plane-failover",
        }
    }

    pub const fn environment(self) -> crate::capability_qualification::Environment {
        match self {
            Self::DurableRestartNixosVm
            | Self::PostEffectUncertaintyNixosVm
            | Self::FrameAndFencingNixosVm
            | Self::RestoreCurrentAdmissionNixosVm
            | Self::QuorumLossAndRecoveryNixosVm => crate::capability_qualification::Environment::NixosVm,
            Self::DurableRestartCrossHost
            | Self::PostEffectUncertaintyCrossHost
            | Self::RemoteFrameCrossHost
            | Self::QuorumLossAndRecoveryCrossHost => crate::capability_qualification::Environment::CrossHost,
        }
    }

    pub const fn expected_rail(self) -> super::super::declaration::ExecutionRail {
        match self.environment() {
            crate::capability_qualification::Environment::NixosVm => {
                super::super::declaration::ExecutionRail::HermeticNixosVm
            }
            crate::capability_qualification::Environment::CrossHost => {
                super::super::declaration::ExecutionRail::MultiHostLan
            }
            _ => super::super::declaration::ExecutionRail::HermeticNixosVm,
        }
    }

    pub const fn expected_evidence_kind(self) -> FamilyEvidenceKind {
        match self {
            Self::DurableRestartNixosVm | Self::DurableRestartCrossHost => FamilyEvidenceKind::DurableRestart,
            Self::PostEffectUncertaintyNixosVm | Self::PostEffectUncertaintyCrossHost => {
                FamilyEvidenceKind::PostEffectUncertainty
            }
            Self::FrameAndFencingNixosVm | Self::RemoteFrameCrossHost => FamilyEvidenceKind::TransportFrameAndFencing,
            Self::RestoreCurrentAdmissionNixosVm => FamilyEvidenceKind::WorldRestoreCurrentAdmission,
            Self::QuorumLossAndRecoveryNixosVm | Self::QuorumLossAndRecoveryCrossHost => {
                FamilyEvidenceKind::ControlPlaneRaftDynamic
            }
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.as_str() == id)
    }
}

/// Strictly disjoint per-family evidence kinds preventing cross-family substitution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FamilyEvidenceKind {
    DurableRestart,
    PostEffectUncertainty,
    TransportFrameAndFencing,
    WorldRestoreCurrentAdmission,
    ControlPlaneRaftDynamic,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum FamilyEvidencePayload {
    DurableRestart {
        pre_restart_store_ref: String,
        post_restart_store_ref: String,
        committed_records_verified: u64,
        independent_readback_host: String,
    },
    PostEffectUncertainty {
        external_observer_host: String,
        effect_observed_ref: String,
        classified_uncertain: bool,
        silent_replays: u64,
    },
    TransportFrameAndFencing {
        sender_endpoint: String,
        receiver_endpoint: String,
        transport_path: String,
        authenticated_frames_verified: u64,
        wrong_peer_denied: bool,
        stale_generation_denied: bool,
        clean_teardown_verified: bool,
    },
    WorldRestoreCurrentAdmission {
        pre_restart_admission_ref: String,
        restored_admission_ref: String,
        stale_admission_denied: bool,
        deterministic_continuation_verified: bool,
    },
    ControlPlaneRaftDynamic {
        dynamic_bundle: super::super::bundle::DynamicDigested,
    },
}

impl FamilyEvidencePayload {
    pub const fn kind(&self) -> FamilyEvidenceKind {
        match self {
            Self::DurableRestart { .. } => FamilyEvidenceKind::DurableRestart,
            Self::PostEffectUncertainty { .. } => FamilyEvidenceKind::PostEffectUncertainty,
            Self::TransportFrameAndFencing { .. } => FamilyEvidenceKind::TransportFrameAndFencing,
            Self::WorldRestoreCurrentAdmission { .. } => FamilyEvidenceKind::WorldRestoreCurrentAdmission,
            Self::ControlPlaneRaftDynamic { .. } => FamilyEvidenceKind::ControlPlaneRaftDynamic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyEvidenceHeader {
    pub schema: String,
    pub capability_id: String,
    pub family_id: String,
    pub environment: crate::capability_qualification::Environment,
    pub execution_rail: String,
    pub network_backend: String,
    pub provenance_mode: String,
    pub binding_ref: String,
    pub declaration_ref: String,
    pub selection_ref: String,
    pub evidence_kind: FamilyEvidenceKind,
    pub producer_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyEvidenceArtifact {
    pub header: FamilyEvidenceHeader,
    pub placement_readback: Option<super::super::placement::PhysicalPlacementReadback>,
    pub payload: FamilyEvidencePayload,
    pub controller_signature: crate::live_reliability::authority::SignedInvocation,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct VerifiedFamilyRow {
    pub capability_id: &'static str,
    pub family_id: &'static str,
    pub environment: crate::capability_qualification::Environment,
    pub evidence_ref: String,
    pub binding_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FamilyRowStatus {
    NotRecorded,
    BoundedObserved(VerifiedFamilyRow),
    Denied(super::super::issue::DynamicIssue),
}

impl FamilyRowStatus {
    pub const fn status_label(&self) -> &'static str {
        match self {
            Self::NotRecorded => "not-recorded",
            Self::BoundedObserved(_) => "bounded-observed",
            Self::Denied(_) => "denied",
        }
    }
}

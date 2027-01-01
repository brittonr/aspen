use molten_core::world_replay::*;

use super::super::*;

pub struct PlaybackPorts<'a> {
    pub materialization: &'a mut dyn WorldReplayMaterializationPort,
    pub restore: &'a mut dyn WorldReplayRestorePort,
    pub admission: &'a mut dyn WorldReplayAdmissionPort,
    pub transitions: &'a mut dyn WorldReplayTransitionPort,
    pub capture: &'a mut dyn WorldReplayCapturePort,
    pub receipts: &'a mut dyn WorldReplayReceiptPort,
}

#[derive(Debug, Clone)]
pub struct PlaybackRunOutcome {
    pub plan: PlaybackBlueprint,
    pub trace_record: CanonicalPlaybackEntry,
    pub capsule_record: CanonicalPlaybackEntry,
    pub plan_record: CanonicalPlaybackEntry,
    pub restore: PlaybackRestoreObservation,
    pub admission: PlaybackAdmissionObservation,
    pub executions: Vec<PlaybackExecutionObservation>,
    pub captures: Vec<PlaybackCaptureObservation>,
    pub divergence_record: Option<CanonicalPlaybackEntry>,
    pub receipt: PlaybackReceipt,
    pub receipt_record: CanonicalPlaybackEntry,
}

pub struct PlaybackImportPorts<'a> {
    pub validation: &'a mut dyn WorldReplayImportValidationPort,
    pub publication: &'a mut dyn WorldReplayImportPublicationPort,
    pub receipts: &'a mut dyn WorldReplayReceiptPort,
}

#[derive(Debug, Clone)]
pub struct PlaybackImportOutcome {
    pub verifications: Vec<PlaybackImportVerification>,
    pub staged_refs: Vec<String>,
    pub receipt: PlaybackImportReceipt,
    pub receipt_record: CanonicalPlaybackEntry,
}

#[derive(Debug, Clone)]
pub struct PlaybackExportOutcome {
    pub capsule_record: CanonicalPlaybackEntry,
    pub observations: Vec<PlaybackExchangeObservation>,
}

use molten_core::world_replay::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackMemberPayload {
    pub object_ref: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackMaterializationObservation {
    pub object_ref: String,
    pub observation_ref: String,
    pub available: bool,
    pub identity_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackRestoreObservation {
    pub observation_ref: String,
    pub profile_ref: String,
    pub cohort_ref: Option<String>,
    pub logical_fallback_used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackAdmissionObservation {
    pub observation_ref: String,
    pub trace_ref: String,
    pub capsule_ref: String,
    pub profile_ref: String,
    pub generation: u64,
    pub authority_admitted: bool,
    pub artifact_admitted: bool,
    pub schema_admitted: bool,
    pub resource_admitted: bool,
    pub runtime_admitted: bool,
    pub effect_admitted: bool,
}

impl PlaybackAdmissionObservation {
    pub const fn admitted(&self) -> bool {
        self.authority_admitted
            && self.artifact_admitted
            && self.schema_admitted
            && self.resource_admitted
            && self.runtime_admitted
            && self.effect_admitted
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackExecutionObservation {
    pub observation_ref: String,
    pub position: u64,
    pub input_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackCaptureObservation {
    pub observation_ref: String,
    pub transition: PlaybackTransitionObservation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackImportVerification {
    pub object_ref: String,
    pub observation_ref: String,
    pub byte_length: u64,
    pub canonical: bool,
    pub identity_verified: bool,
    pub sensitive_plaintext_found: bool,
    pub bearer_material_found: bool,
    pub decryption_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackExchangeObservation {
    pub object_ref: String,
    pub observation_ref: String,
    pub locator_hint: String,
}

pub trait WorldReplayMaterializationPort {
    fn materialize(
        &mut self,
        member: &PlaybackPodMember,
    ) -> molten_node_host::error::Result<PlaybackMaterializationObservation>;
}

pub trait WorldReplayRestorePort {
    fn restore_logical(
        &mut self,
        profile: &PlaybackProfile,
        initial_commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
    ) -> molten_node_host::error::Result<PlaybackRestoreObservation>;

    fn restore_opaque_exact(
        &mut self,
        profile: &PlaybackProfile,
        initial_commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
    ) -> molten_node_host::error::Result<PlaybackRestoreObservation>;
}

pub trait WorldReplayAdmissionPort {
    fn observe_current(
        &mut self,
        trace: &PlaybackTransitionTrail,
        capsule: &PlaybackPod,
    ) -> molten_node_host::error::Result<PlaybackAdmissionObservation>;
}

pub trait WorldReplayTransitionPort {
    /// Execute one transition. Every recorded observation the transition
    /// consumes comes from `observations`; an original effect is denied there.
    fn execute_transition(
        &mut self,
        step: &PlaybackTransitionStep,
        observations: &mut super::CapturedPlaybackObservations,
    ) -> molten_node_host::error::Result<PlaybackExecutionObservation>;
}

pub trait WorldReplayCapturePort {
    fn capture_successor(
        &mut self,
        step: &PlaybackTransitionStep,
        execution: &PlaybackExecutionObservation,
    ) -> molten_node_host::error::Result<PlaybackCaptureObservation>;
}

pub trait WorldReplayImportValidationPort {
    fn verify_member(
        &mut self,
        member: &PlaybackPodMember,
        payload: &PlaybackMemberPayload,
    ) -> molten_node_host::error::Result<PlaybackImportVerification>;
}

pub trait WorldReplayImportPublicationPort {
    fn stage_member(
        &mut self,
        member: &PlaybackPodMember,
        payload: &PlaybackMemberPayload,
        verification: &PlaybackImportVerification,
    ) -> molten_node_host::error::Result<String>;

    fn publish_available(
        &mut self,
        capsule_ref: &str,
        staged_refs: &[String],
    ) -> molten_node_host::error::Result<String>;
}

pub trait WorldReplayExchangePort {
    fn export_member(
        &mut self,
        member: &PlaybackPodMember,
        payload: &PlaybackMemberPayload,
    ) -> molten_node_host::error::Result<PlaybackExchangeObservation>;

    fn import_member(
        &mut self,
        member: &PlaybackPodMember,
        locator_hint: &str,
    ) -> molten_node_host::error::Result<PlaybackMemberPayload>;
}

pub trait WorldReplayReceiptPort {
    fn publish(&mut self, record: &super::CanonicalPlaybackEntry) -> molten_node_host::error::Result<String>;
}

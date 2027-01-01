use molten_core::world_replay::*;

use super::observations::*;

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
        observations: &mut crate::CapturedPlaybackObservations,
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
    fn publish(&mut self, record: &crate::CanonicalPlaybackEntry) -> molten_node_host::error::Result<String>;
}

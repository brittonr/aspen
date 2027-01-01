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
    pub length_bytes: u64,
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

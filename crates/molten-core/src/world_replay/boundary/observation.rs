use super::super::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// What a recorded observation returned.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PlaybackSightingOutcome {
    /// A result value, identified by content and length.
    Result { result_ref: String, length_bytes: u64 },
    /// A typed error class.
    Error { error_class: String },
}

impl PlaybackSightingOutcome {
    pub const fn byte_length(&self) -> u64 {
        match self {
            Self::Result { length_bytes, .. } => *length_bytes,
            Self::Error { .. } => 0,
        }
    }
}

/// The place a transition consumes one recorded observation.
///
/// Slots order by transition step, then by explicit logical position inside
/// the step. Wall-clock arrival never orders a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSightingSlot {
    pub step_position: u64,
    pub logical_position: u64,
    pub source_id: String,
    /// The operation or request identifier the transition issued.
    pub operation_id: String,
    /// The canonical identity of the request the source answered.
    pub request_ref: String,
}

impl PlaybackSightingSlot {
    /// The replay-stable order key.
    pub const fn order_key(&self) -> (u64, u64) {
        (self.step_position, self.logical_position)
    }

    /// Whether another slot names the same source, operation, and request.
    pub fn binds_same_request(&self, other: &Self) -> bool {
        self.source_id == other.source_id
            && self.operation_id == other.operation_id
            && self.request_ref == other.request_ref
    }
}

/// One sealed recorded observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedPlaybackSighting {
    pub observation_ref: String,
    pub slot: PlaybackSightingSlot,
    pub outcome: PlaybackSightingOutcome,
    pub protection: PlaybackMemberProtection,
    pub protection_profile_ref: String,
    pub adapter_cohort_ref: String,
    /// The wall-clock arrival the recorder saw, kept as an observation only.
    pub arrival_observation: Option<u64>,
}

/// A claim an opaque diagnostic makes about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpaqueDiagnosticClaim {
    /// Detached forensic evidence. The only admitted claim.
    DetachedDiagnostic,
    SatisfiesObservation,
    LogicalWorldRoot,
    GrantsAuthority,
    SemanticEquivalence,
}

/// A detached opaque diagnostic, such as a native-process replay descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpaquePlaybackDiagnostic {
    pub descriptor_ref: String,
    pub length_bytes: u64,
    pub cohort_ref: String,
    pub claims: Vec<OpaqueDiagnosticClaim>,
    /// Optional ChaosControl native-process descriptor binding.
    pub native_process: Option<NativeProcessDiagnostic>,
}

/// Replay class declared by a ChaosControl native-process descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeProcessPlaybackClass {
    RecordedOnly,
    RecordReplayMatched,
}

/// Detached binding to one ChaosControl native-process descriptor.
///
/// Molten retains only the producer identities and declared shape. It never
/// interprets records, derives observations, or promotes the descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeProcessDiagnostic {
    pub profile_ref: String,
    pub descriptor_ref: String,
    pub producer_cohort: String,
    pub replay_class: NativeProcessPlaybackClass,
    pub record_count: u32,
    pub non_claims: Vec<String>,
}

/// The observation ledger of one transition trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSightingLedger {
    pub schema: String,
    pub ledger_ref: String,
    pub inventory_ref: String,
    pub trace_ref: String,
    /// Every source the recording reached, deterministic and simulated
    /// sources included, in canonical identifier order.
    pub reached_sources: Vec<String>,
    /// The slots the recorded transitions consumed, in replay order.
    pub slots: Vec<PlaybackSightingSlot>,
    /// The recorded observations, in replay order.
    pub observations: Vec<RecordedPlaybackSighting>,
}

/// The complete observation boundary a replay request carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSightingEdge {
    pub inventory: PlaybackSourceManifest,
    pub ledger: PlaybackSightingLedger,
    pub opaque_diagnostics: Vec<OpaquePlaybackDiagnostic>,
}

// r[impl molten.world_replay_boundary.observations]
pub fn identify_recorded_playback_sighting(observation: &RecordedPlaybackSighting) -> Result<String, PlaybackIssue> {
    let mut hasher = blake3::Hasher::new_derive_key(REPLAY_OBSERVATION_IDENTITY_DOMAIN);
    update_slot(&mut hasher, &observation.slot)?;
    match &observation.outcome {
        PlaybackSightingOutcome::Result {
            result_ref,
            length_bytes,
        } => {
            update_text(&mut hasher, "result")?;
            update_text(&mut hasher, result_ref)?;
            update_number(&mut hasher, *length_bytes);
        }
        PlaybackSightingOutcome::Error { error_class } => {
            update_text(&mut hasher, "error")?;
            update_text(&mut hasher, error_class)?;
        }
    }
    update_text(&mut hasher, observation.protection.as_str())?;
    if let PlaybackMemberProtection::Ciphertext { descriptor_ref } = &observation.protection {
        update_text(&mut hasher, descriptor_ref)?;
    }
    update_text(&mut hasher, &observation.protection_profile_ref)?;
    update_text(&mut hasher, &observation.adapter_cohort_ref)?;
    update_optional_number(&mut hasher, observation.arrival_observation);
    let digest = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(valid_reference(&digest));
    debug_assert_ne!(digest, observation.slot.request_ref);
    Ok(digest)
}

// r[impl molten.world_replay_boundary.observations]
pub fn identify_playback_sighting_ledger(ledger: &PlaybackSightingLedger) -> Result<String, PlaybackIssue> {
    let mut hasher = blake3::Hasher::new_derive_key(REPLAY_OBSERVATION_LEDGER_IDENTITY_DOMAIN);
    update_text(&mut hasher, &ledger.schema)?;
    update_text(&mut hasher, &ledger.inventory_ref)?;
    update_text(&mut hasher, &ledger.trace_ref)?;
    update_usize(&mut hasher, ledger.reached_sources.len())?;
    for source in &ledger.reached_sources {
        update_text(&mut hasher, source)?;
    }
    update_usize(&mut hasher, ledger.slots.len())?;
    for slot in &ledger.slots {
        update_slot(&mut hasher, slot)?;
    }
    update_usize(&mut hasher, ledger.observations.len())?;
    for observation in &ledger.observations {
        update_text(&mut hasher, &observation.observation_ref)?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update_slot(hasher: &mut blake3::Hasher, slot: &PlaybackSightingSlot) -> Result<(), PlaybackIssue> {
    update_number(hasher, slot.step_position);
    update_number(hasher, slot.logical_position);
    update_text(hasher, &slot.source_id)?;
    update_text(hasher, &slot.operation_id)?;
    update_text(hasher, &slot.request_ref)
}

/// One exact reason the observation boundary blocks replay.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlaybackEdgeBlocker {
    InvalidRecord(&'static str),
    InventoryIdentityMismatch,
    LedgerIdentityMismatch,
    DuplicateSource(String),
    NonCanonicalSourceOrder,
    /// An external mutation is declared deterministic or simulated, so replay
    /// would repeat it.
    MutationNotSealed(String),
    /// The inventory belongs to another replay profile.
    ProfileDrift,
    /// The ledger names another inventory or another trace.
    LedgerBindingMismatch(&'static str),
    UnknownSource(String),
    UnsupportedSource(String),
    /// A slot names a source whose handling is not recorded observation.
    UnrecordedHandling(String),
    StepOutsideTrace(u64),
    MissingObservation {
        step_position: u64,
        logical_position: u64,
    },
    ExtraObservation {
        step_position: u64,
        logical_position: u64,
    },
    DuplicateObservation {
        step_position: u64,
        logical_position: u64,
    },
    WrongSource {
        step_position: u64,
        logical_position: u64,
    },
    WrongRequest {
        step_position: u64,
        logical_position: u64,
    },
    OrderingDivergence {
        step_position: u64,
        logical_position: u64,
    },
    ObservationIdentityMismatch(String),
    AdapterDrift(String),
    ProtectionDrift(String),
    PlaintextSecret(String),
    MalformedObservation(String),
    OpaqueCohortMismatch(String),
    OpaqueOverclaim(String),
    /// A receipt claims more than logical replay of its profile.
    Overclaim(&'static str),
    LimitExceeded(&'static str),
}

use super::super::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The kind of a nondeterministic source at the semantic host boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackSourceKind {
    Hostcall,
    EffectPort,
    SchedulerDecision,
    AsyncEvent,
    Clock,
    Entropy,
    ExternalRead,
    RuntimeObservation,
}

impl PlaybackSourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hostcall => "hostcall",
            Self::EffectPort => "effect-port",
            Self::SchedulerDecision => "scheduler-decision",
            Self::AsyncEvent => "async-event",
            Self::Clock => "clock",
            Self::Entropy => "entropy",
            Self::ExternalRead => "external-read",
            Self::RuntimeObservation => "runtime-observation",
        }
    }
}

/// How replay treats a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackSourceHandling {
    /// The source is a pure function of replayed state.
    Deterministic,
    /// A seeded or virtual model reproduces the source, such as virtual time.
    Simulated,
    /// Replay returns the sealed recorded observation.
    RecordedObservation,
    /// The profile cannot replay the source; reaching it blocks replay.
    Unsupported,
}

impl PlaybackSourceHandling {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Deterministic => "deterministic",
            Self::Simulated => "simulated",
            Self::RecordedObservation => "recorded-observation",
            Self::Unsupported => "unsupported",
        }
    }
}

/// One inventory row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSource {
    pub source_id: String,
    pub kind: PlaybackSourceKind,
    pub handling: PlaybackSourceHandling,
    /// The source writes, sends, publishes, releases, or calls outside the
    /// world. Replay never repeats it.
    pub is_external_mutation: bool,
    /// Recorded values from the source must not be stored as public plaintext.
    pub is_sensitive: bool,
}

/// The closed source inventory of one replay profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSourceManifest {
    pub schema: String,
    pub inventory_ref: String,
    /// The replay profile the inventory belongs to.
    pub profile_ref: String,
    /// The adapter cohort that records and replays observations.
    pub adapter_cohort_ref: String,
    /// The protection profile recorded observations follow.
    pub protection_profile_ref: String,
    /// The one opaque-diagnostic cohort the profile admits, if any.
    pub opaque_diagnostic_cohort_ref: Option<String>,
    /// The sources in canonical identifier order.
    pub sources: Vec<PlaybackSource>,
}

impl PlaybackSourceManifest {
    pub fn source(&self, source_id: &str) -> Option<&PlaybackSource> {
        self.sources
            .binary_search_by(|source| source.source_id.as_str().cmp(source_id))
            .ok()
            .map(|index| &self.sources[index])
    }
}

// r[impl molten.world_replay_boundary.inventory]
pub fn identify_playback_source_manifest(inventory: &PlaybackSourceManifest) -> Result<String, PlaybackIssue> {
    let mut hasher = blake3::Hasher::new_derive_key(REPLAY_SOURCE_INVENTORY_IDENTITY_DOMAIN);
    update_text(&mut hasher, &inventory.schema)?;
    update_text(&mut hasher, &inventory.profile_ref)?;
    update_text(&mut hasher, &inventory.adapter_cohort_ref)?;
    update_text(&mut hasher, &inventory.protection_profile_ref)?;
    update_optional_text(&mut hasher, inventory.opaque_diagnostic_cohort_ref.as_deref())?;
    update_usize(&mut hasher, inventory.sources.len())?;
    for source in &inventory.sources {
        update_text(&mut hasher, &source.source_id)?;
        update_text(&mut hasher, source.kind.as_str())?;
        update_text(&mut hasher, source.handling.as_str())?;
        update_bool(&mut hasher, source.is_external_mutation);
        update_bool(&mut hasher, source.is_sensitive);
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

/// Validate that the inventory is closed, canonical, and self-identified.
// r[impl molten.world_replay_boundary.inventory]
pub fn validate_playback_source_manifest(inventory: &PlaybackSourceManifest) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    if inventory.schema != REPLAY_SOURCE_INVENTORY_SCHEMA {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("inventory-schema"));
    }
    let references = [
        (&inventory.profile_ref, "inventory-profile-ref"),
        (&inventory.adapter_cohort_ref, "inventory-adapter-cohort-ref"),
        (&inventory.protection_profile_ref, "inventory-protection-profile-ref"),
    ];
    for (reference, label) in references {
        if !valid_reference(reference) {
            blockers.push(PlaybackEdgeBlocker::InvalidRecord(label));
        }
    }
    if inventory
        .opaque_diagnostic_cohort_ref
        .as_deref()
        .is_some_and(|reference| !valid_reference(reference))
    {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("inventory-opaque-cohort-ref"));
    }
    if inventory.sources.is_empty() || inventory.sources.len() > MAX_REPLAY_SOURCES {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("inventory-source-count"));
    }
    blockers.extend(source_blockers(&inventory.sources));
    match identify_playback_source_manifest(inventory) {
        Ok(identity) if identity == inventory.inventory_ref => {}
        Ok(_) | Err(_) => blockers.push(PlaybackEdgeBlocker::InventoryIdentityMismatch),
    }
    debug_assert!(!blockers.is_empty() || inventory.schema == REPLAY_SOURCE_INVENTORY_SCHEMA);
    debug_assert!(!blockers.is_empty() || !inventory.sources.is_empty());
    blockers
}

fn source_blockers(sources: &[PlaybackSource]) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    for pair in sources.windows(2) {
        match pair[0].source_id.cmp(&pair[1].source_id) {
            core::cmp::Ordering::Less => {}
            core::cmp::Ordering::Equal => {
                blockers.push(PlaybackEdgeBlocker::DuplicateSource(pair[1].source_id.clone()))
            }
            core::cmp::Ordering::Greater => blockers.push(PlaybackEdgeBlocker::NonCanonicalSourceOrder),
        }
    }
    for source in sources {
        if !valid_edge_text(&source.source_id) {
            blockers.push(PlaybackEdgeBlocker::InvalidRecord("source-id"));
        }
        let is_sealed = matches!(
            source.handling,
            PlaybackSourceHandling::RecordedObservation | PlaybackSourceHandling::Unsupported
        );
        if source.is_external_mutation && !is_sealed {
            blockers.push(PlaybackEdgeBlocker::MutationNotSealed(source.source_id.clone()));
        }
    }
    debug_assert!(!blockers.is_empty() || sources.windows(2).all(|pair| pair[0].source_id < pair[1].source_id));
    debug_assert!(!blockers.is_empty() || sources.iter().all(|source| valid_edge_text(&source.source_id)));
    blockers
}

/// Bounded identifier text: lowercase ASCII letters, digits, and `:._-`.
pub(crate) fn valid_edge_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_REPLAY_TEXT_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b':' | b'.' | b'_' | b'-'))
}

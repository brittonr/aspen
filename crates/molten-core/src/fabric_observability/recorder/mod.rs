//! Strict separation and sealing of diagnostic vs replay-complete flight-recorder capsules.

use alloc::collections::*;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod checks;

pub use checks::*;

mod policy {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    /// Canonical schema identifier for live flight-recorder capsules.
    pub const FLIGHT_CAPSULE_SCHEMA: &str = "molten.runtime-spine.flight-capsule.v1";
    /// Maximum turns permitted in a single bounded flight-recorder capsule.
    pub const MAX_CAPSULE_TURNS: u32 = 4096;
    /// Maximum effects recorded on any single turn.
    pub const MAX_CAPSULE_EFFECTS_PER_TURN: u32 = 64;
    /// Maximum refs in each closure list (`artifact_refs`, `schema_refs`, `policy_refs`).
    pub const MAX_CAPSULE_CLOSURE_REFS: u32 = 256;
    /// Maximum state entries per snapshot or turn state image.
    pub const MAX_CAPSULE_STATE_ENTRIES: u32 = 4096;

    /// Non-interchangeable flight-recorder capsule class.
    // r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    #[octet::sealed_enum]
    pub enum CapsuleKind {
        /// Scrubbed and/or ring-buffer-evicted diagnostic bundle; exact replay is denied
        /// fail-closed.
        DiagnosticRedacted,
        /// Complete capture with zero evictions, full closure, and complete exportable effect
        /// bytes.
        ReplayComplete,
    }

    impl CapsuleKind {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::DiagnosticRedacted => "diagnostic-redacted",
                Self::ReplayComplete => "replay-complete",
            }
        }

        pub const fn allows_exact_replay(self) -> bool {
            matches!(self, Self::ReplayComplete)
        }

        pub const fn required_capture_scope(self) -> &'static str {
            match self {
                Self::DiagnosticRedacted => "observe:trace-capture",
                Self::ReplayComplete => "observe:trace-capture-replay-complete",
            }
        }
    }

    /// Caller scope presented when requesting a live capsule capture or seal.
    // r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum CapsuleCaptureScope {
        DiagnosticOnly,
        ReplayComplete,
    }

    impl CapsuleCaptureScope {
        pub const fn authorizes(self, kind: CapsuleKind) -> bool {
            match (self, kind) {
                (Self::DiagnosticOnly, CapsuleKind::DiagnosticRedacted) => true,
                (Self::DiagnosticOnly, CapsuleKind::ReplayComplete) => false,
                (Self::ReplayComplete, CapsuleKind::DiagnosticRedacted | CapsuleKind::ReplayComplete) => true,
            }
        }
    }

    /// Delivery/seal-boundary authorization check inputs for fencing capsule sealing on grant
    /// generation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CapsuleSealAuthorization {
        pub requested_kind: CapsuleKind,
        pub held_scope: CapsuleCaptureScope,
        pub capture_grant_generation: u64,
        pub current_grant_generation: u64,
        pub is_grant_revoked: bool,
    }
}
/// Ring-buffer eviction watermark recorded on a flight-recorder capsule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvictionWatermark {
    pub evicted_turn_count: u64,
    pub earliest_retained_turn_index: u64,
}

impl EvictionWatermark {
    pub const fn zero() -> Self {
        Self {
            evicted_turn_count: 0,
            earliest_retained_turn_index: 0,
        }
    }

    pub const fn has_evictions(self) -> bool {
        self.evicted_turn_count > 0 || self.earliest_retained_turn_index > 0
    }
}

/// One recorded effect input/output pair captured within a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleEffectRecord {
    pub sequence: u64,
    pub effect_kind: String,
    pub input_bytes: Vec<u8>,
    pub output_bytes: Vec<u8>,
    pub is_redacted: bool,
    pub is_non_exportable: bool,
}

/// One committed turn captured in a flight-recorder capsule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleTurnRecord {
    pub turn_index: u64,
    pub turn_ref: String,
    pub actor: String,
    pub actor_incarnation_id: Option<String>,
    pub actor_generation: Option<u64>,
    pub cause_kind: String,
    pub causal_parent_ref: Option<String>,
    pub before_state_root: String,
    pub after_state_root: String,
    pub state_entries_after: BTreeMap<String, Vec<u8>>,
    pub effects: Vec<CapsuleEffectRecord>,
}

/// Starting snapshot and artifact/schema/policy closure bound to a capsule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleClosure {
    pub starting_state_root: String,
    pub starting_state_entries: BTreeMap<String, Vec<u8>>,
    pub artifact_refs: Vec<String>,
    pub schema_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub is_closure_complete: bool,
}

/// Canonical flight-recorder capsule payload.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightCapsule {
    pub schema: String,
    pub capsule_id: String,
    pub kind: CapsuleKind,
    pub capture_grant_generation: u64,
    pub eviction_watermark: EvictionWatermark,
    pub closure: CapsuleClosure,
    pub turns: Vec<CapsuleTurnRecord>,
}

/// Why capsule authorization, sealing, or exact-replay validation failed closed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CapsuleIssue {
    SchemaMismatch,
    EmptyCapsuleId,
    MalformedCapsuleId,
    UnauthorizedCaptureScope {
        requested: CapsuleKind,
        held: CapsuleCaptureScope,
    },
    GrantRevokedAtSeal {
        expected_generation: u64,
        current_generation: u64,
    },
    ExactReplayDeniedRedactedCapsule,
    ExactReplayDeniedEvictedTurns {
        evicted_turn_count: u64,
        earliest_retained_turn_index: u64,
    },
    ExactReplayDeniedRedactedEffect {
        turn_index: u64,
        sequence: u64,
    },
    NonExportableEffectBlocksReplayComplete {
        turn_index: u64,
        sequence: u64,
    },
    IncompleteClosure(&'static str),
    MalformedRef(&'static str),
    DuplicateClosureRef(&'static str),
    CollectionLimitExceeded(&'static str),
    NonContiguousTurnIndex {
        expected: u64,
        actual: u64,
    },
    StateRootChainBroken {
        turn_index: u64,
    },
    UnredactedSecretInDiagnosticCapsule {
        turn_index: u64,
        sequence: u64,
    },
}

/// Enforce per-scope capture authority and seal-boundary grant-generation fencing.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
pub fn authorize_capsule_seal(auth: CapsuleSealAuthorization) -> Result<(), CapsuleIssue> {
    if !auth.held_scope.authorizes(auth.requested_kind) {
        return Err(CapsuleIssue::UnauthorizedCaptureScope {
            requested: auth.requested_kind,
            held: auth.held_scope,
        });
    }
    if auth.is_grant_revoked || auth.capture_grant_generation != auth.current_grant_generation {
        return Err(CapsuleIssue::GrantRevokedAtSeal {
            expected_generation: auth.capture_grant_generation,
            current_generation: auth.current_grant_generation,
        });
    }
    Ok(())
}

/// Produce a scrubbed `CapsuleKind::DiagnosticRedacted` copy of a capsule using `redaction`.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
pub fn seal_diagnostic_capsule(capsule: &FlightCapsule, redaction: &RedactionPolicy) -> FlightCapsule {
    let marker_bytes = redaction.marker().as_bytes().to_vec();
    let turns = capsule.turns.iter().map(|turn| seal_diagnostic_turn(turn, redaction, &marker_bytes)).collect();
    FlightCapsule {
        kind: CapsuleKind::DiagnosticRedacted,
        turns,
        ..capsule.clone()
    }
}

fn seal_diagnostic_turn(
    turn: &CapsuleTurnRecord,
    redaction: &RedactionPolicy,
    marker_bytes: &[u8],
) -> CapsuleTurnRecord {
    let effects = turn.effects.iter().map(|effect| seal_diagnostic_effect(effect, redaction, marker_bytes)).collect();
    CapsuleTurnRecord {
        effects,
        ..turn.clone()
    }
}

fn seal_diagnostic_effect(
    effect: &CapsuleEffectRecord,
    redaction: &RedactionPolicy,
    marker_bytes: &[u8],
) -> CapsuleEffectRecord {
    let input = redaction.redact_bytes(&effect.effect_kind, &effect.input_bytes);
    let output = redaction.redact_bytes(&effect.effect_kind, &effect.output_bytes);
    let is_redacted = effect.is_redacted || effect.is_non_exportable || input.is_redacted || output.is_redacted;
    let input_bytes = if effect.is_non_exportable {
        marker_bytes.to_vec()
    } else {
        input.bytes
    };
    let output_bytes = if effect.is_non_exportable {
        marker_bytes.to_vec()
    } else {
        output.bytes
    };
    debug_assert!(!effect.is_non_exportable || is_redacted);
    debug_assert!(!effect.is_non_exportable || input_bytes == marker_bytes);
    CapsuleEffectRecord {
        sequence: effect.sequence,
        effect_kind: effect.effect_kind.clone(),
        input_bytes,
        output_bytes,
        is_redacted,
        is_non_exportable: effect.is_non_exportable,
    }
}

pub use policy::*;

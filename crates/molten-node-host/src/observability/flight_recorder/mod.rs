//! Bounded flight recorder fencing every capsule seal on the current grant generation, strictly
//! separating `DiagnosticRedacted` (`observe:trace-capture`) from `ReplayComplete`
//! (`observe:trace-capture-replay-complete`), and opening empty-root offline `TimeTravelSession`
//! debug sessions.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Required scope for `DiagnosticRedacted` flight-recorder captures.
pub const SCOPE_TRACE_CAPTURE_DIAGNOSTIC: &str = "observe:trace-capture";
/// Required scope for `ReplayComplete` flight-recorder captures.
pub const SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE: &str = "observe:trace-capture-replay-complete";

/// Request parameters for sealing a live flight-recorder capsule.
pub struct CapsuleCaptureRequest<'a> {
    pub capsule_id: &'a str,
    pub requested_kind: molten_core::fabric_observability::CapsuleKind,
    pub grant: &'a super::ObserveGrant,
    pub now_ms: u64,
}

/// Fail-closed error returned by [`FlightRecorder`] or offline empty-root time-travel opening.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FlightRecorderError {
    UnrecognizedScope(String),
    GrantExpired { expires_at_ms: u64, now_ms: u64 },
    Capsule(Vec<molten_core::fabric_observability::CapsuleIssue>),
    NonEmptyReplayRoot(String),
    InvalidReplayRoot(String),
    Codec(String),
}

impl core::fmt::Display for FlightRecorderError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnrecognizedScope(scope) => write!(formatter, "unrecognized trace-capture scope `{scope}`"),
            Self::GrantExpired { expires_at_ms, now_ms } => {
                write!(formatter, "trace-capture grant expired at {expires_at_ms}ms (now {now_ms}ms)")
            }
            Self::Capsule(issues) => write!(formatter, "flight capsule validation failed: {issues:?}"),
            Self::NonEmptyReplayRoot(path) => {
                write!(formatter, "offline time-travel debug requires an empty state root, but `{path}` is non-empty")
            }
            Self::InvalidReplayRoot(reason) => write!(formatter, "invalid offline replay root: {reason}"),
            Self::Codec(reason) => write!(formatter, "flight capsule codec error: {reason}"),
        }
    }
}

impl core::error::Error for FlightRecorderError {}

/// Parse a capability scope string into a typed [`CapsuleCaptureScope`].
///
/// # Errors
/// Returns [`FlightRecorderError::UnrecognizedScope`] if the scope is neither
/// `observe:trace-capture` nor `observe:trace-capture-replay-complete`.
pub fn parse_capture_scope(
    scope: &str,
) -> Result<molten_core::fabric_observability::CapsuleCaptureScope, FlightRecorderError> {
    match scope {
        SCOPE_TRACE_CAPTURE_DIAGNOSTIC => Ok(molten_core::fabric_observability::CapsuleCaptureScope::DiagnosticOnly),
        SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE => {
            Ok(molten_core::fabric_observability::CapsuleCaptureScope::ReplayComplete)
        }
        other => Err(FlightRecorderError::UnrecognizedScope(String::from(other))),
    }
}

/// Opt-in fixed-capacity live flight recorder.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone)]
pub struct FlightRecorder {
    max_turns: usize,
    redaction: molten_core::fabric_observability::RedactionPolicy,
    closure: molten_core::fabric_observability::CapsuleClosure,
    turns: std::collections::VecDeque<molten_core::fabric_observability::CapsuleTurnRecord>,
    evicted_turn_count: u64,
}

impl FlightRecorder {
    /// Construct a fixed-capacity flight recorder anchored to an initial [`CapsuleClosure`].
    #[must_use]
    pub fn new(
        max_turns: u64,
        closure: molten_core::fabric_observability::CapsuleClosure,
        redaction: molten_core::fabric_observability::RedactionPolicy,
    ) -> Self {
        let hard_max = usize::try_from(molten_core::fabric_observability::MAX_CAPSULE_TURNS).unwrap_or(4_096);
        let bounded = usize::try_from(max_turns).unwrap_or(hard_max).clamp(1, hard_max);
        Self {
            max_turns: bounded,
            redaction,
            closure,
            turns: std::collections::VecDeque::with_capacity(bounded.min(64)),
            evicted_turn_count: 0,
        }
    }

    /// Append a committed turn to the fixed-capacity ring, updating eviction watermarks and
    /// advancing the retained starting snapshot root when an older turn is evicted.
    pub fn record_turn(&mut self, turn: molten_core::fabric_observability::CapsuleTurnRecord) {
        if self.turns.len() >= self.max_turns
            && let Some(evicted) = self.turns.pop_front()
        {
            self.evicted_turn_count = self.evicted_turn_count.saturating_add(1);
            self.closure.starting_state_root = evicted.after_state_root;
            self.closure.starting_state_entries = evicted.state_entries_after;
        }
        self.turns.push_back(turn);
    }

    #[must_use]
    pub fn eviction_watermark(&self) -> molten_core::fabric_observability::EvictionWatermark {
        molten_core::fabric_observability::EvictionWatermark {
            evicted_turn_count: self.evicted_turn_count,
            earliest_retained_turn_index: self.turns.front().map_or(self.evicted_turn_count, |t| t.turn_index),
        }
    }

    #[must_use]
    pub fn retained_turns(&self) -> u64 {
        self.turns.len() as u64
    }

    /// Seal a live capsule, fencing seal authorization on `fence`'s current grant generation and
    /// strictly enforcing `DiagnosticRedacted` vs `ReplayComplete` scope and completeness rules.
    ///
    /// # Errors
    /// Returns [`FlightRecorderError`] fail-closed if the grant is expired/revoked/stale, the
    /// caller holds `DiagnosticOnly` while requesting `ReplayComplete`, or exact-replay invariants
    /// (zero evictions, complete closure, zero non-exportable/redacted effects) fail.
    pub fn seal_capsule(
        &self,
        request: &CapsuleCaptureRequest<'_>,
        fence: &super::ObserveGrantFence,
    ) -> Result<molten_core::fabric_observability::FlightCapsule, FlightRecorderError> {
        if request.now_ms >= request.grant.expires_at_ms {
            return Err(FlightRecorderError::GrantExpired {
                expires_at_ms: request.grant.expires_at_ms,
                now_ms: request.now_ms,
            });
        }
        let held_scope = parse_capture_scope(&request.grant.scope)?;
        let current_generation = fence.current_generation();
        let is_grant_revoked = fence.is_grant_revoked(&request.grant.grant_id);
        molten_core::fabric_observability::authorize_capsule_seal(
            molten_core::fabric_observability::CapsuleSealAuthorization {
                requested_kind: request.requested_kind,
                held_scope,
                capture_grant_generation: request.grant.generation,
                current_grant_generation: current_generation,
                is_grant_revoked,
            },
        )
        .map_err(|issue| FlightRecorderError::Capsule(vec![issue]))?;

        let raw_capsule = molten_core::fabric_observability::FlightCapsule {
            schema: String::from(molten_core::fabric_observability::FLIGHT_CAPSULE_SCHEMA),
            capsule_id: String::from(request.capsule_id),
            kind: request.requested_kind,
            capture_grant_generation: current_generation,
            eviction_watermark: self.eviction_watermark(),
            closure: self.closure.clone(),
            turns: self.turns.iter().cloned().collect(),
        };

        match request.requested_kind {
            molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted => {
                let scrubbed =
                    molten_core::fabric_observability::seal_diagnostic_capsule(&raw_capsule, &self.redaction);
                molten_core::fabric_observability::validate_capsule_for_kind(&scrubbed, &self.redaction)
                    .map_err(FlightRecorderError::Capsule)?;
                debug_assert!(!is_grant_revoked);
                debug_assert_eq!(scrubbed.capture_grant_generation, current_generation);
                Ok(scrubbed)
            }
            molten_core::fabric_observability::CapsuleKind::ReplayComplete => {
                molten_core::fabric_observability::validate_capsule_for_exact_replay(&raw_capsule)
                    .map_err(FlightRecorderError::Capsule)?;
                debug_assert!(!is_grant_revoked);
                debug_assert_eq!(raw_capsule.capture_grant_generation, current_generation);
                Ok(raw_capsule)
            }
        }
    }
}

/// Open an offline, network-disabled [`TimeTravelSession`] inside an explicitly empty state root,
/// refusing non-empty state roots and `DiagnosticRedacted`/evicted capsules fail-closed.
///
/// Never creates or modifies any file inside `empty_state_root`.
///
/// # Errors
/// Returns [`FlightRecorderError`] if `empty_state_root` is missing, non-empty, or `capsule` fails
/// exact-replay validation.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
pub fn open_offline_time_travel_in_empty_root(
    capsule: molten_core::fabric_observability::FlightCapsule,
    empty_state_root: &std::path::Path,
) -> Result<molten_core::fabric_observability::TimeTravelSession, FlightRecorderError> {
    let mut entries = std::fs::read_dir(empty_state_root)
        .map_err(|error| FlightRecorderError::InvalidReplayRoot(format!("{}: {error}", empty_state_root.display())))?;
    if entries.next().is_some() {
        return Err(FlightRecorderError::NonEmptyReplayRoot(empty_state_root.display().to_string()));
    }
    molten_core::fabric_observability::TimeTravelSession::open_exact_replay(capsule)
        .map_err(FlightRecorderError::Capsule)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectExportability {
    Exportable,
    NonExportable,
}

/// Helper to build a deterministic [`CapsuleEffectRecord`] for capture tests and CLI harnesses.
#[must_use]
pub fn make_capsule_effect(
    sequence: u64,
    effect_kind: impl Into<String>,
    input_bytes: Vec<u8>,
    output_bytes: Vec<u8>,
    exportability: EffectExportability,
) -> molten_core::fabric_observability::CapsuleEffectRecord {
    let is_non_exportable = match exportability {
        EffectExportability::Exportable => false,
        EffectExportability::NonExportable => true,
    };
    molten_core::fabric_observability::CapsuleEffectRecord {
        sequence,
        effect_kind: effect_kind.into(),
        input_bytes,
        output_bytes,
        is_redacted: false,
        is_non_exportable,
    }
}

/// Helper to build a deterministic [`CapsuleClosure`] with canonical starting state entries.
#[must_use]
pub fn make_complete_capsule_closure(
    starting_state_root: impl Into<String>,
    starting_state_entries: std::collections::BTreeMap<String, Vec<u8>>,
    artifact_refs: Vec<String>,
    schema_refs: Vec<String>,
    policy_refs: Vec<String>,
) -> molten_core::fabric_observability::CapsuleClosure {
    molten_core::fabric_observability::CapsuleClosure {
        starting_state_root: starting_state_root.into(),
        starting_state_entries,
        artifact_refs,
        schema_refs,
        policy_refs,
        is_closure_complete: true,
    }
}

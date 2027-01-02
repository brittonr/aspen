//! Fail-closed structural, redaction, and exact-replay checks for [`FlightCapsule`].

use alloc::collections::*;

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Validate a capsule against the invariants of its declared [`CapsuleKind`].
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
pub fn validate_capsule_for_kind(
    capsule: &FlightCapsule,
    redaction: &RedactionPolicy,
) -> Result<(), Vec<CapsuleIssue>> {
    let mut issues = validate_common_structure(capsule);
    match capsule.kind {
        CapsuleKind::ReplayComplete => validate_replay_complete_requirements(capsule, &mut issues),
        CapsuleKind::DiagnosticRedacted => validate_diagnostic_redaction(capsule, redaction, &mut issues),
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

/// Fail-closed gate required before exact offline deterministic replay or time-travel stepping.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
pub fn validate_capsule_for_exact_replay(capsule: &FlightCapsule) -> Result<(), Vec<CapsuleIssue>> {
    let mut issues = Vec::new();
    if !capsule.kind.allows_exact_replay() {
        issues.push(CapsuleIssue::ExactReplayDeniedRedactedCapsule);
    }
    issues.extend(validate_common_structure(capsule));
    validate_replay_complete_requirements(capsule, &mut issues);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

fn exceeds_u32(len: usize, maximum: u32) -> bool {
    match u32::try_from(len) {
        Ok(actual) => actual > maximum,
        Err(_) => true,
    }
}

fn validate_common_structure(capsule: &FlightCapsule) -> Vec<CapsuleIssue> {
    let mut issues = Vec::new();
    if capsule.schema != FLIGHT_CAPSULE_SCHEMA {
        issues.push(CapsuleIssue::SchemaMismatch);
    }
    if capsule.capsule_id.is_empty() {
        issues.push(CapsuleIssue::EmptyCapsuleId);
    } else if capsule.capsule_id.len() > MAX_OBSERVATION_TEXT_BYTES
        || !crate::fabric::valid_fabric_token(&capsule.capsule_id)
    {
        issues.push(CapsuleIssue::MalformedCapsuleId);
    }
    if !crate::fabric::valid_blake3_ref(&capsule.closure.starting_state_root) {
        issues.push(CapsuleIssue::MalformedRef("starting_state_root"));
    }
    if exceeds_u32(capsule.closure.starting_state_entries.len(), MAX_CAPSULE_STATE_ENTRIES) {
        issues.push(CapsuleIssue::CollectionLimitExceeded("starting_state_entries"));
    }
    validate_closure_ref_list("artifact_refs", &capsule.closure.artifact_refs, &mut issues);
    validate_closure_ref_list("schema_refs", &capsule.closure.schema_refs, &mut issues);
    validate_closure_ref_list("policy_refs", &capsule.closure.policy_refs, &mut issues);
    validate_turns(capsule, &mut issues);
    debug_assert!(!issues.is_empty() || capsule.schema == FLIGHT_CAPSULE_SCHEMA);
    debug_assert!(!issues.is_empty() || !capsule.capsule_id.is_empty());
    issues
}

fn validate_closure_ref_list(field: &'static str, refs: &[String], issues: &mut impl VecSink<CapsuleIssue>) {
    if exceeds_u32(refs.len(), MAX_CAPSULE_CLOSURE_REFS) {
        issues.push_item(CapsuleIssue::CollectionLimitExceeded(field));
    }
    let mut seen = BTreeSet::new();
    for reference in refs {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push_item(CapsuleIssue::MalformedRef(field));
        }
        if !seen.insert(reference.as_str()) {
            issues.push_item(CapsuleIssue::DuplicateClosureRef(field));
        }
    }
}

fn validate_turns(capsule: &FlightCapsule, issues: &mut Vec<CapsuleIssue>) {
    let before = issues.len();
    if exceeds_u32(capsule.turns.len(), MAX_CAPSULE_TURNS) {
        issues.push(CapsuleIssue::CollectionLimitExceeded("turns"));
    }
    let mut expected_index = capsule.eviction_watermark.earliest_retained_turn_index;
    let mut expected_before_root = capsule.closure.starting_state_root.as_str();
    for turn in &capsule.turns {
        if turn.turn_index != expected_index {
            issues.push(CapsuleIssue::NonContiguousTurnIndex {
                expected: expected_index,
                actual: turn.turn_index,
            });
        }
        validate_turn_refs(turn, expected_before_root, issues);
        if exceeds_u32(turn.effects.len(), MAX_CAPSULE_EFFECTS_PER_TURN) {
            issues.push(CapsuleIssue::CollectionLimitExceeded("turn_effects"));
        }
        if exceeds_u32(turn.state_entries_after.len(), MAX_CAPSULE_STATE_ENTRIES) {
            issues.push(CapsuleIssue::CollectionLimitExceeded("turn_state_entries"));
        }
        expected_index = expected_index.saturating_add(1);
        expected_before_root = turn.after_state_root.as_str();
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(expected_index >= capsule.eviction_watermark.earliest_retained_turn_index);
}

fn validate_turn_refs(turn: &CapsuleTurnRecord, expected_before_root: &str, issues: &mut Vec<CapsuleIssue>) {
    let before = issues.len();
    if !crate::fabric::valid_blake3_ref(&turn.turn_ref) {
        issues.push(CapsuleIssue::MalformedRef("turn_ref"));
    }
    if !crate::fabric::valid_blake3_ref(&turn.before_state_root) {
        issues.push(CapsuleIssue::MalformedRef("before_state_root"));
    }
    if !crate::fabric::valid_blake3_ref(&turn.after_state_root) {
        issues.push(CapsuleIssue::MalformedRef("after_state_root"));
    }
    if let Some(parent) = turn.causal_parent_ref.as_deref()
        && !crate::fabric::valid_blake3_ref(parent)
    {
        issues.push(CapsuleIssue::MalformedRef("causal_parent_ref"));
    }
    if turn.before_state_root != expected_before_root {
        issues.push(CapsuleIssue::StateRootChainBroken {
            turn_index: turn.turn_index,
        });
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || turn.before_state_root == expected_before_root);
}

fn validate_replay_complete_requirements(capsule: &FlightCapsule, issues: &mut Vec<CapsuleIssue>) {
    let before = issues.len();
    if capsule.eviction_watermark.has_evictions() {
        issues.push(CapsuleIssue::ExactReplayDeniedEvictedTurns {
            evicted_turn_count: capsule.eviction_watermark.evicted_turn_count,
            earliest_retained_turn_index: capsule.eviction_watermark.earliest_retained_turn_index,
        });
    }
    if !capsule.closure.is_closure_complete {
        issues.push(CapsuleIssue::IncompleteClosure("closure_marked_incomplete"));
    }
    if capsule.closure.artifact_refs.is_empty() {
        issues.push(CapsuleIssue::IncompleteClosure("artifact_refs"));
    }
    if capsule.closure.schema_refs.is_empty() {
        issues.push(CapsuleIssue::IncompleteClosure("schema_refs"));
    }
    if capsule.closure.policy_refs.is_empty() {
        issues.push(CapsuleIssue::IncompleteClosure("policy_refs"));
    }
    for turn in &capsule.turns {
        for effect in &turn.effects {
            if effect.is_redacted {
                issues.push(CapsuleIssue::ExactReplayDeniedRedactedEffect {
                    turn_index: turn.turn_index,
                    sequence: effect.sequence,
                });
            }
            if effect.is_non_exportable {
                issues.push(CapsuleIssue::NonExportableEffectBlocksReplayComplete {
                    turn_index: turn.turn_index,
                    sequence: effect.sequence,
                });
            }
        }
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || !capsule.eviction_watermark.has_evictions());
}

fn validate_diagnostic_redaction(
    capsule: &FlightCapsule,
    redaction: &RedactionPolicy,
    issues: &mut impl VecSink<CapsuleIssue>,
) {
    for turn in &capsule.turns {
        for effect in &turn.effects {
            if effect.is_redacted {
                continue;
            }
            let is_input_sensitive = core::str::from_utf8(&effect.input_bytes)
                .ok()
                .and_then(|text| redaction.classify_value(text))
                .is_some();
            let is_output_sensitive = core::str::from_utf8(&effect.output_bytes)
                .ok()
                .and_then(|text| redaction.classify_value(text))
                .is_some();
            if is_input_sensitive || is_output_sensitive {
                issues.push_item(CapsuleIssue::UnredactedSecretInDiagnosticCapsule {
                    turn_index: turn.turn_index,
                    sequence: effect.sequence,
                });
            }
        }
    }
}

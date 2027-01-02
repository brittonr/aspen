//! The lifecycle decision and its `plugin-lifecycle-fsm-decision-v1` record.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::table::*;
use super::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DECISION_CHECKS: [(&str, &str); 4] = [
    ("reviewed-transition-table", PLUGIN_DECISION_PASS),
    ("explicit-guard-facts", PLUGIN_DECISION_PASS),
    ("authority-closure-bound", PLUGIN_DECISION_PASS),
    ("no-ambient-authority", PLUGIN_DECISION_PASS),
];

/// The fields of one decision record.
struct DecisionRecord<'a> {
    decision: &'a str,
    prior_state: PluginLifecycleState,
    event: PluginLifecycleEvent,
    next_state: PluginLifecycleState,
    manifest_ref: &'a str,
    guard_refs: &'a [String],
    side_effect_class: &'a str,
    is_authority_closed: bool,
    diagnostics: &'a [String],
}

fn guard_refs(snapshot: &GuardSnapshot<'_>) -> Result<Vec<String>> {
    let mut count = 0_usize;
    for reference in snapshot.refs.into_iter().flatten() {
        rule::reference(reference, molten_preserves_core::view::FieldLabel("plugin lifecycle FSM guard ref"))?;
        count = count.saturating_add(1);
        ensure_count_at_most(count, MAX_PLUGIN_REFS, "plugin lifecycle FSM guard refs")?;
    }
    Ok(snapshot.refs.into_iter().flatten().map(str::to_owned).collect())
}

fn decision_value(input: &DecisionRecord<'_>) -> Result<PackedValue> {
    rule::reference(input.manifest_ref, molten_preserves_core::view::FieldLabel("plugin lifecycle FSM manifest ref"))?;
    rule::references(input.guard_refs, "plugin lifecycle FSM guard ref")?;
    Ok(record("plugin-lifecycle-fsm-decision-v1", vec![
        string(PLUGIN_LIFECYCLE_FSM_DECISION_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("prior-state"), input.prior_state.as_str()),
        tagged_text(molten_preserves_core::view::FieldLabel("event"), input.event.as_str()),
        tagged_text(molten_preserves_core::view::FieldLabel("next-state"), input.next_state.as_str()),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), input.manifest_ref),
        tagged("guards", refs_sequence(input.guard_refs)),
        tagged_text(molten_preserves_core::view::FieldLabel("side-effect"), input.side_effect_class),
        tagged("authority-closed", bool_value(BooleanAtom::from(input.is_authority_closed))),
        tagged("diagnostics", texts(input.diagnostics)),
        checks_value(&DECISION_CHECKS),
    ]))
}

/// Admits the request's event when the table allows it and no diagnostic was raised.
pub(super) fn transition_decision(
    kind: PluginLifecycleEvaluationKind,
    manifest_ref: &str,
    snapshot: &GuardSnapshot<'_>,
    diagnostics: Vec<String>,
) -> Result<PluginLifecycleStateDecision> {
    rule::reference(manifest_ref, molten_preserves_core::view::FieldLabel("plugin lifecycle FSM manifest ref"))?;
    let facts = &snapshot.facts;
    let prior_state = table::prior_state(kind, snapshot);
    let event = table::event_of(kind);
    let is_admitted = table::transition_allows(prior_state, event, facts) && diagnostics.is_empty();
    let decision = if is_admitted {
        PLUGIN_DECISION_PASS
    } else {
        PLUGIN_DECISION_DENY
    };
    let next_state = table::next_state(prior_state, event, is_admitted, facts);
    let side_effect_class = table::side_effect_class(event, is_admitted);
    let guard_refs = guard_refs(snapshot)?;
    let is_authority_closed = facts.removal_passes || next_state == PluginLifecycleState::Removed;
    let value = decision_value(&DecisionRecord {
        decision,
        prior_state,
        event,
        next_state,
        manifest_ref,
        guard_refs: &guard_refs,
        side_effect_class,
        is_authority_closed,
        diagnostics: &diagnostics,
    })?;
    debug_assert_eq!(decision == PLUGIN_DECISION_PASS, is_admitted);
    debug_assert!(!side_effect_class.is_empty());
    Ok(PluginLifecycleStateDecision {
        decision: decision.to_owned(),
        diagnostics,
        side_effect_authorized: is_admitted && side_effect_class != PLUGIN_LIFECYCLE_SIDE_EFFECT_NONE,
        authority_closed: is_authority_closed,
        prior_state,
        event,
        next_state,
        guard_refs,
        side_effect_class: side_effect_class.to_owned(),
        value,
    })
}

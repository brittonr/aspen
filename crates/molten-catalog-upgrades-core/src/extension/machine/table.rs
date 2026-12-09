//! The reviewed lifecycle transition table: the prior state the receipts establish, the event a
//! request raises, the guards each event needs, and the state and side effect it yields.

use super::*;
use crate::extension::vocab::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Whether each receipt passed and binds the manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GuardFacts {
    pub(super) install_passes: bool,
    pub(super) permission_passes: bool,
    pub(super) activation_passes: bool,
    pub(super) hostcall_passes: bool,
    pub(super) health_passes: bool,
    pub(super) removal_passes: bool,
    pub(super) upgrade_passes: bool,
    pub(super) negotiation_passes: bool,
    pub(super) compatibility_passes: bool,
}

/// The guard facts and the refs of the receipts behind them, in guard order: install,
/// permission, activation, hostcall, health, removal, upgrade, negotiation, compatibility,
/// recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GuardSnapshot<'a> {
    pub(super) refs: [Option<&'a str>; 10],
    pub(super) has_health_receipt: bool,
    pub(super) facts: GuardFacts,
}

impl<'a> GuardSnapshot<'a> {
    pub(super) fn of(input: &PluginLifecycleStateInput<'a>, facts: GuardFacts) -> Self {
        Self {
            refs: [
                input.install.map(|receipt| receipt.receipt_ref.as_str()),
                input.permission.map(|receipt| receipt.receipt_ref.as_str()),
                input.activation.map(|receipt| receipt.receipt_ref.as_str()),
                input.hostcall.map(|receipt| receipt.receipt_ref.as_str()),
                input.health.map(|receipt| receipt.receipt_ref.as_str()),
                input.removal.map(|receipt| receipt.receipt_ref.as_str()),
                input.upgrade.map(|receipt| receipt.receipt_ref.as_str()),
                input.negotiation.map(|receipt| receipt.receipt_ref.as_str()),
                input.compatibility.map(|receipt| receipt.receipt_ref.as_str()),
                input.recovery_receipt_ref,
            ],
            has_health_receipt: input.health.is_some(),
            facts,
        }
    }
}

fn is_in_use(state: PluginLifecycleState) -> bool {
    matches!(state, PluginLifecycleState::Active | PluginLifecycleState::Healthy)
}

fn complete_trace_allowed(facts: &GuardFacts) -> bool {
    [
        facts.install_passes,
        facts.permission_passes,
        facts.activation_passes,
        facts.hostcall_passes,
        facts.health_passes,
        facts.removal_passes,
        facts.upgrade_passes,
        facts.negotiation_passes,
        facts.compatibility_passes,
    ]
    .into_iter()
    .all(core::convert::identity)
}

pub(super) fn transition_allows(
    prior_state: PluginLifecycleState,
    event: PluginLifecycleEvent,
    facts: &GuardFacts,
) -> bool {
    match event {
        PluginLifecycleEvent::CompleteTrace => complete_trace_allowed(facts),
        PluginLifecycleEvent::Activate => {
            prior_state == PluginLifecycleState::Permitted && facts.activation_passes && facts.negotiation_passes
        }
        PluginLifecycleEvent::Hostcall => {
            let is_usable = facts.hostcall_passes && facts.health_passes && facts.negotiation_passes;
            is_in_use(prior_state) && is_usable && !facts.removal_passes
        }
        PluginLifecycleEvent::Upgrade => {
            let is_usable = facts.upgrade_passes && facts.health_passes && facts.compatibility_passes;
            is_in_use(prior_state) && is_usable && !facts.removal_passes
        }
        PluginLifecycleEvent::Remove => is_in_use(prior_state) && facts.removal_passes,
    }
}

fn pre_activation_state(facts: &GuardFacts) -> PluginLifecycleState {
    if facts.permission_passes {
        return PluginLifecycleState::Permitted;
    }
    if facts.install_passes {
        return PluginLifecycleState::Installed;
    }
    PluginLifecycleState::ManifestDeclared
}

fn active_state(snapshot: &GuardSnapshot<'_>) -> PluginLifecycleState {
    let facts = &snapshot.facts;
    if facts.removal_passes {
        return PluginLifecycleState::Removed;
    }
    if facts.health_passes {
        return PluginLifecycleState::Healthy;
    }
    if snapshot.has_health_receipt {
        return PluginLifecycleState::Degraded;
    }
    if facts.activation_passes {
        return PluginLifecycleState::Active;
    }
    pre_activation_state(facts)
}

pub(super) fn prior_state(kind: PluginLifecycleEvaluationKind, snapshot: &GuardSnapshot<'_>) -> PluginLifecycleState {
    match kind {
        PluginLifecycleEvaluationKind::CompleteTrace => PluginLifecycleState::ManifestDeclared,
        PluginLifecycleEvaluationKind::ActivationRequest => pre_activation_state(&snapshot.facts),
        PluginLifecycleEvaluationKind::HostcallRequest
        | PluginLifecycleEvaluationKind::UpgradeRequest
        | PluginLifecycleEvaluationKind::RemovalRequest => active_state(snapshot),
    }
}

pub(super) fn event_of(kind: PluginLifecycleEvaluationKind) -> PluginLifecycleEvent {
    match kind {
        PluginLifecycleEvaluationKind::CompleteTrace => PluginLifecycleEvent::CompleteTrace,
        PluginLifecycleEvaluationKind::ActivationRequest => PluginLifecycleEvent::Activate,
        PluginLifecycleEvaluationKind::HostcallRequest => PluginLifecycleEvent::Hostcall,
        PluginLifecycleEvaluationKind::UpgradeRequest => PluginLifecycleEvent::Upgrade,
        PluginLifecycleEvaluationKind::RemovalRequest => PluginLifecycleEvent::Remove,
    }
}

/// The state after an admitted event; a denied event stays in the prior state.
pub(super) fn next_state(
    prior_state: PluginLifecycleState,
    event: PluginLifecycleEvent,
    is_admitted: bool,
    facts: &GuardFacts,
) -> PluginLifecycleState {
    if !is_admitted {
        return prior_state;
    }
    match event {
        PluginLifecycleEvent::CompleteTrace if facts.upgrade_passes => PluginLifecycleState::Upgraded,
        PluginLifecycleEvent::CompleteTrace if facts.removal_passes => PluginLifecycleState::Removed,
        PluginLifecycleEvent::CompleteTrace | PluginLifecycleEvent::Hostcall => prior_state,
        PluginLifecycleEvent::Activate => PluginLifecycleState::Active,
        PluginLifecycleEvent::Upgrade => PluginLifecycleState::Upgraded,
        PluginLifecycleEvent::Remove => PluginLifecycleState::Removed,
    }
}

/// The side effect an admitted event authorizes; a denied event authorizes none.
pub(super) fn side_effect_class(event: PluginLifecycleEvent, is_admitted: bool) -> &'static str {
    if !is_admitted {
        return PLUGIN_LIFECYCLE_SIDE_EFFECT_NONE;
    }
    match event {
        PluginLifecycleEvent::CompleteTrace => "trace-replay",
        PluginLifecycleEvent::Activate => "plugin-activation",
        PluginLifecycleEvent::Hostcall => "hostcall",
        PluginLifecycleEvent::Upgrade => "upgrade-cutover",
        PluginLifecycleEvent::Remove => "authority-closing-removal",
    }
}

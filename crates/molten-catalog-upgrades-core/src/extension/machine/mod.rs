//! The plugin lifecycle state machine: receipt evidence becomes guard facts, the reviewed
//! transition table admits or denies one event, and the decision record binds its guards.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod audit;
mod table;
mod verdict;

use molten_preserves_core::model::*;

use crate::extension::docket::charter::*;
use crate::extension::docket::phase::*;
use crate::extension::docket::setup::*;
use crate::extension::docket::swap::*;
use crate::extension::docket::vitals::*;
use crate::extension::gate::ticket::*;
use crate::extension::pact::accord::*;
use crate::extension::pact::drift::*;
use crate::extension::wire::*;
use crate::failure::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PluginLifecycleEvaluationKind {
    CompleteTrace,
    ActivationRequest,
    HostcallRequest,
    UpgradeRequest,
    RemovalRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginLifecycleStateInput<'a> {
    pub evaluation_kind: PluginLifecycleEvaluationKind,
    pub manifest: &'a PluginManifest,
    pub install: Option<&'a PluginInstallReceipt>,
    pub permission: Option<&'a PluginPermissionReceipt>,
    pub activation: Option<&'a PluginLifecycleReceipt>,
    pub hostcall: Option<&'a PluginHostcallReceipt>,
    pub health: Option<&'a PluginHealthReceipt>,
    pub removal: Option<&'a PluginRemovalReceipt>,
    pub upgrade: Option<&'a PluginUpgradeReceipt>,
    pub negotiation: Option<&'a PluginNegotiationReceipt>,
    pub compatibility: Option<&'a PluginCompatibilityReceipt>,
    pub recovery_receipt_ref: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PluginLifecycleState {
    ManifestDeclared,
    Installed,
    Permitted,
    Active,
    Healthy,
    Degraded,
    Removed,
    Upgraded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PluginLifecycleEvent {
    CompleteTrace,
    Activate,
    Hostcall,
    Upgrade,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLifecycleStateDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub side_effect_authorized: bool,
    pub authority_closed: bool,
    pub prior_state: PluginLifecycleState,
    pub event: PluginLifecycleEvent,
    pub next_state: PluginLifecycleState,
    pub guard_refs: Vec<String>,
    pub side_effect_class: String,
    pub value: PackedValue,
}

impl PluginLifecycleState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ManifestDeclared => "manifest-declared",
            Self::Installed => "installed",
            Self::Permitted => "permitted",
            Self::Active => "active",
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Removed => "removed",
            Self::Upgraded => "upgraded",
        }
    }
}

impl PluginLifecycleEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CompleteTrace => "complete-trace",
            Self::Activate => "activate",
            Self::Hostcall => "hostcall",
            Self::Upgrade => "upgrade",
            Self::Remove => "remove",
        }
    }
}

/// Evaluates one lifecycle request against the supplied receipts: each receipt must pass and bind
/// this manifest, the request's prerequisites must hold, and the transition table must admit the
/// event from the prior state the receipts establish.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_plugin_lifecycle_state(input: &PluginLifecycleStateInput<'_>) -> Result<PluginLifecycleStateDecision> {
    rule::optional_reference(input.recovery_receipt_ref, "plugin lifecycle recovery receipt ref")?;
    let mut diagnostics = Vec::new();
    let guards = audit::guard_facts(input, &mut diagnostics)?;
    audit::push_request_gaps(input, &guards, &mut diagnostics)?;
    let snapshot = table::GuardSnapshot::of(input, guards);
    verdict::transition_decision(input.evaluation_kind, &input.manifest.manifest_ref, &snapshot, diagnostics)
}

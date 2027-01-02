//! Receipt evidence as guard facts: each receipt must pass and bind this manifest, and each request
//! kind names the evidence it requires.

use molten_preserves_core::bounded::*;

use super::table::*;
use super::*;
use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// One receipt's decision, whether it binds this manifest, and the denial for each failure.
struct Evidence<'a> {
    decision: &'a str,
    is_bound: bool,
    failed: &'static str,
    mismatch: &'static str,
}

fn push(diagnostics: &mut impl PushLimited<String>, diagnostic: &str) -> Result<()> {
    Ok(DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, PLUGIN_LIFECYCLE_DIAGNOSTICS).push(diagnostic)?)
}

/// Absent evidence fails silently; a failed or unbound receipt fails with its denial.
fn passes(evidence: Option<Evidence<'_>>, diagnostics: &mut impl PushLimited<String>) -> Result<bool> {
    let Some(evidence) = evidence else {
        return Ok(false);
    };
    if evidence.decision != PLUGIN_DECISION_PASS {
        push(diagnostics, evidence.failed)?;
        return Ok(false);
    }
    if !evidence.is_bound {
        push(diagnostics, evidence.mismatch)?;
    }
    Ok(evidence.is_bound)
}

struct PluginRefPair<'a> {
    plugin_ref: &'a str,
    manifest_ref: &'a str,
}

fn binds(pair: PluginRefPair<'_>, manifest: &PluginManifest) -> bool {
    pair.plugin_ref == manifest.plugin_ref && pair.manifest_ref == manifest.manifest_ref
}

fn install_passes(input: &PluginLifecycleStateInput<'_>, diagnostics: &mut impl PushLimited<String>) -> Result<bool> {
    let manifest = input.manifest;
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!manifest.artifact_ref.is_empty());
    let Some(install) = input.install else {
        push(diagnostics, PLUGIN_LIFECYCLE_INSTALL_MISSING)?;
        return Ok(false);
    };
    let evidence = Evidence {
        decision: &install.decision,
        is_bound: binds(
            PluginRefPair {
                plugin_ref: &install.plugin_ref,
                manifest_ref: &install.manifest_ref,
            },
            manifest,
        ) && install.artifact_ref == manifest.artifact_ref,
        failed: PLUGIN_LIFECYCLE_INSTALL_FAILED,
        mismatch: PLUGIN_LIFECYCLE_INSTALL_FAILED,
    };
    passes(Some(evidence), diagnostics)
}

fn hostcall_passes(
    hostcall: Option<&PluginHostcallReceipt>,
    manifest: &PluginManifest,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!manifest.manifest_ref.is_empty());
    let evidence = hostcall.map(|hostcall| Evidence {
        decision: &hostcall.decision,
        is_bound: binds(
            PluginRefPair {
                plugin_ref: &hostcall.plugin_ref,
                manifest_ref: &hostcall.manifest_ref,
            },
            manifest,
        ),
        failed: PLUGIN_LIFECYCLE_HOSTCALL_FAILED,
        mismatch: PLUGIN_LIFECYCLE_HOSTCALL_BINDING_MISMATCH,
    });
    if !passes(evidence, diagnostics)? {
        return Ok(false);
    }
    let is_declared = hostcall.is_some_and(|hostcall| {
        manifest.hostcall_refs.contains(&hostcall.hostcall_ref) || !manifest.extension_contract_refs.is_empty()
    });
    if !is_declared {
        push(diagnostics, PLUGIN_LIFECYCLE_HOSTCALL_UNDECLARED)?;
    }
    Ok(is_declared)
}

/// Absent health evidence passes; failed health passes only with a recovery receipt.
fn health_passes(
    health: Option<&PluginHealthReceipt>,
    manifest: &PluginManifest,
    recovery_receipt_ref: Option<&str>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let Some(health) = health else {
        return Ok(true);
    };
    let is_usable = health.manifest_ref == manifest.manifest_ref
        && (health.decision == PLUGIN_DECISION_PASS || recovery_receipt_ref.is_some());
    if !is_usable {
        push(diagnostics, PLUGIN_LIFECYCLE_HEALTH_FAILED)?;
    }
    Ok(is_usable)
}

/// Contract negotiation and compatibility evidence, required only when the manifest binds
/// contracts.
fn contract_passes(
    input: &PluginLifecycleStateInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<(bool, bool)> {
    let manifest = input.manifest;
    if manifest.extension_contract_refs.is_empty() {
        return Ok((true, true));
    }
    debug_assert!(!manifest.manifest_ref.is_empty());
    debug_assert!(!manifest.extension_contract_refs.is_empty());
    let negotiation = input.negotiation.map(|negotiation| Evidence {
        decision: &negotiation.decision,
        is_bound: negotiation.manifest_ref == manifest.manifest_ref
            && rule::contains_all(&negotiation.selected_contract_refs, &manifest.extension_contract_refs),
        failed: PLUGIN_LIFECYCLE_NEGOTIATION_FAILED,
        mismatch: PLUGIN_LIFECYCLE_NEGOTIATION_BINDING_MISMATCH,
    });
    let is_negotiation_ok = passes(negotiation, diagnostics)?;
    let compatibility = input.compatibility.map(|compatibility| Evidence {
        decision: &compatibility.decision,
        is_bound: compatibility.old_manifest_ref == manifest.manifest_ref,
        failed: PLUGIN_LIFECYCLE_COMPATIBILITY_FAILED,
        mismatch: PLUGIN_LIFECYCLE_COMPATIBILITY_BINDING_MISMATCH,
    });
    Ok((is_negotiation_ok, passes(compatibility, diagnostics)?))
}

/// Every guard fact, evaluated in receipt order with each receipt's denials.
pub(super) fn guard_facts(
    input: &PluginLifecycleStateInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<GuardFacts> {
    let manifest = input.manifest;
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!manifest.manifest_ref.is_empty());
    let is_install_ok = install_passes(input, diagnostics)?;
    let permission = input.permission.map(|permission| Evidence {
        decision: &permission.decision,
        is_bound: binds(
            PluginRefPair {
                plugin_ref: &permission.plugin_ref,
                manifest_ref: &permission.manifest_ref,
            },
            manifest,
        ),
        failed: PLUGIN_LIFECYCLE_PERMISSION_FAILED,
        mismatch: PLUGIN_LIFECYCLE_PERMISSION_BINDING_MISMATCH,
    });
    let is_permission_ok = passes(permission, diagnostics)?;
    let activation = input.activation.map(|activation| Evidence {
        decision: &activation.decision,
        is_bound: binds(
            PluginRefPair {
                plugin_ref: &activation.plugin_ref,
                manifest_ref: &activation.manifest_ref,
            },
            manifest,
        ) && activation.operation == PLUGIN_LIFECYCLE_ACTIVATION_OPERATION,
        failed: PLUGIN_LIFECYCLE_ACTIVATION_FAILED,
        mismatch: PLUGIN_LIFECYCLE_ACTIVATION_BINDING_MISMATCH,
    });
    let is_activation_ok = passes(activation, diagnostics)?;
    let is_hostcall_ok = hostcall_passes(input.hostcall, manifest, diagnostics)?;
    let is_health_ok = health_passes(input.health, manifest, input.recovery_receipt_ref, diagnostics)?;
    let removal = input.removal.map(|removal| Evidence {
        decision: &removal.decision,
        is_bound: binds(
            PluginRefPair {
                plugin_ref: &removal.plugin_ref,
                manifest_ref: &removal.manifest_ref,
            },
            manifest,
        ),
        failed: PLUGIN_LIFECYCLE_REMOVAL_FAILED,
        mismatch: PLUGIN_LIFECYCLE_REMOVAL_BINDING_MISMATCH,
    });
    let is_removal_ok = passes(removal, diagnostics)?;
    let upgrade = input.upgrade.map(|upgrade| Evidence {
        decision: &upgrade.decision,
        is_bound: upgrade.old_manifest_ref == manifest.manifest_ref,
        failed: PLUGIN_LIFECYCLE_UPGRADE_FAILED,
        mismatch: PLUGIN_LIFECYCLE_UPGRADE_BINDING_MISMATCH,
    });
    let is_upgrade_ok = passes(upgrade, diagnostics)?;
    let (is_negotiation_ok, is_compatibility_ok) = contract_passes(input, diagnostics)?;
    Ok(GuardFacts {
        install_passes: is_install_ok,
        permission_passes: is_permission_ok,
        activation_passes: is_activation_ok,
        hostcall_passes: is_hostcall_ok,
        health_passes: is_health_ok,
        removal_passes: is_removal_ok,
        upgrade_passes: is_upgrade_ok,
        negotiation_passes: is_negotiation_ok,
        compatibility_passes: is_compatibility_ok,
    })
}

fn requires_activation(kind: PluginLifecycleEvaluationKind) -> bool {
    match kind {
        PluginLifecycleEvaluationKind::ActivationRequest => false,
        PluginLifecycleEvaluationKind::HostcallRequest
        | PluginLifecycleEvaluationKind::UpgradeRequest
        | PluginLifecycleEvaluationKind::RemovalRequest
        | PluginLifecycleEvaluationKind::CompleteTrace => true,
    }
}

fn requires_healthy_use(kind: PluginLifecycleEvaluationKind) -> bool {
    match kind {
        PluginLifecycleEvaluationKind::ActivationRequest
        | PluginLifecycleEvaluationKind::HostcallRequest
        | PluginLifecycleEvaluationKind::UpgradeRequest => true,
        PluginLifecycleEvaluationKind::RemovalRequest | PluginLifecycleEvaluationKind::CompleteTrace => false,
    }
}

fn requires_negotiation(kind: PluginLifecycleEvaluationKind) -> bool {
    match kind {
        PluginLifecycleEvaluationKind::ActivationRequest
        | PluginLifecycleEvaluationKind::HostcallRequest
        | PluginLifecycleEvaluationKind::CompleteTrace => true,
        PluginLifecycleEvaluationKind::UpgradeRequest | PluginLifecycleEvaluationKind::RemovalRequest => false,
    }
}

/// The request's missing prerequisites: every request needs permission; the rest depend on the
/// request kind and on whether the manifest binds contracts. Removal closes hostcall and upgrade
/// authority.
pub(super) fn push_request_gaps(
    input: &PluginLifecycleStateInput<'_>,
    facts: &GuardFacts,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<()> {
    let kind = input.evaluation_kind;
    let has_contracts = !input.manifest.extension_contract_refs.is_empty();
    let is_closing_request =
        matches!(kind, PluginLifecycleEvaluationKind::HostcallRequest | PluginLifecycleEvaluationKind::UpgradeRequest);
    let gaps = [
        (!facts.permission_passes, PLUGIN_LIFECYCLE_PERMISSION_MISSING),
        (requires_activation(kind) && !facts.activation_passes, PLUGIN_LIFECYCLE_ACTIVATION_MISSING),
        (requires_healthy_use(kind) && !facts.health_passes, PLUGIN_LIFECYCLE_HEALTH_FAILED),
        (
            has_contracts && requires_negotiation(kind) && !facts.negotiation_passes,
            PLUGIN_LIFECYCLE_NEGOTIATION_MISSING,
        ),
        (
            has_contracts && kind == PluginLifecycleEvaluationKind::UpgradeRequest && !facts.compatibility_passes,
            PLUGIN_LIFECYCLE_COMPATIBILITY_MISSING,
        ),
        (is_closing_request && facts.removal_passes, PLUGIN_LIFECYCLE_AUTHORITY_CLOSED),
    ];
    for (_, diagnostic) in gaps.into_iter().filter(|(is_gap, _)| *is_gap) {
        push(diagnostics, diagnostic)?;
    }
    debug_assert!(!input.manifest.manifest_ref.is_empty());
    debug_assert_eq!(gaps.len(), 6);
    Ok(())
}

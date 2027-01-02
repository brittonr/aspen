//! Operational-grant-only hot-renewal FSM (`Active`, `RenewalWarning`, `ExpiredNewOpsDenied`,
//! `Revoked`) strictly separated from [`StartupProductionDecision`].
//!
//! Pure `#![no_std]` + `alloc`: zero production-approval windows, zero startup-decision reload,
//! zero new protected effects under expired or revoked operational grants.
// r[impl molten.authority.zero_downtime_hot_renewal]

use alloc::collections::*;

use super::*;
use crate::hot_rotation::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Pure lifecycle state of an operational UCAN grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationalGrantState {
    /// Grant is valid and outside its hot-renewal lead window.
    Active,
    /// Grant is valid and inside `[expires_at_secs - rotation_lead_secs, expires_at_secs)`;
    /// in-place hot renewal should execute before expiry.
    RenewalWarning,
    /// Grant expiry has passed without hot renewal; zero new protected effects are admitted.
    ExpiredNewOpsDenied,
    /// Grant, subject, issuer, or parent grant is explicitly revoked; immediate fail-closed denial.
    Revoked,
}

/// Pure FSM step output produced by [`evaluate_operational_grant_fsm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationalGrantFsmReport {
    pub state: OperationalGrantState,
    pub is_new_effect_admitted: bool,
    pub rotation_plan: Option<UcanHotRotationPlan>,
    pub denial: Option<HotRotationDenial>,
}

/// Evaluate the operational-grant-only hot-renewal FSM at `input.now_secs`.
#[must_use]
pub fn evaluate_operational_grant_fsm(input: &HotRotationEvalInput<'_>) -> OperationalGrantFsmReport {
    match evaluate_hot_rotation(input) {
        UcanHotRotationDecision::KeepCurrent { .. } => OperationalGrantFsmReport {
            state: OperationalGrantState::Active,
            is_new_effect_admitted: true,
            rotation_plan: None,
            denial: None,
        },
        UcanHotRotationDecision::RotateInPlace(plan) => OperationalGrantFsmReport {
            state: OperationalGrantState::RenewalWarning,
            is_new_effect_admitted: true,
            rotation_plan: Some(plan),
            denial: None,
        },
        UcanHotRotationDecision::Denied(denial) => {
            let state = match &denial {
                HotRotationDenial::GrantRevoked { .. } => OperationalGrantState::Revoked,
                HotRotationDenial::GrantExpired { .. }
                | HotRotationDenial::EpochRegression { .. }
                | HotRotationDenial::InvalidPolicy(_)
                | HotRotationDenial::InvalidGrant(_) => OperationalGrantState::ExpiredNewOpsDenied,
            };
            OperationalGrantFsmReport {
                state,
                is_new_effect_admitted: false,
                rotation_plan: None,
                denial: Some(denial),
            }
        }
    }
}

/// Immutable latest-generation operational grant snapshot suitable for atomic in-place
/// `n0-watcher` publication (`Watchable<ActiveOperationalGrantSet>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveOperationalGrantSet {
    generation_epoch: u64,
    active_grant: UcanGrantState,
    startup_decision: StartupProductionDecision,
}

impl ActiveOperationalGrantSet {
    /// Construct the initial operational grant snapshot paired with the node's immutable startup
    /// production decision.
    #[must_use]
    pub fn initial(active_grant: UcanGrantState, startup_decision: StartupProductionDecision) -> Self {
        Self {
            generation_epoch: 1,
            active_grant,
            startup_decision,
        }
    }

    #[must_use]
    pub const fn generation_epoch(&self) -> u64 {
        self.generation_epoch
    }

    #[must_use]
    pub fn active_grant(&self) -> &UcanGrantState {
        &self.active_grant
    }

    #[must_use]
    pub fn startup_decision(&self) -> &StartupProductionDecision {
        &self.startup_decision
    }
}

/// Inputs for validating an in-place operational grant generation swap.
pub struct HotRotationSwapInput<'a> {
    pub current: &'a ActiveOperationalGrantSet,
    pub expected_plan: &'a UcanHotRotationPlan,
    pub next_grant: UcanGrantState,
    pub policy: &'a UcanHotRotationPolicy,
    pub now_secs: u64,
    pub revoked_refs: &'a BTreeSet<String>,
}

/// Validate a freshly issued operational grant against `expected_plan` and produce the next
/// [`ActiveOperationalGrantSet`] generation in place while keeping `startup_decision` untouched.
///
/// # Errors
/// Returns [`HotRotationDenial`] fail-closed if the replacement grant mismatches the plan,
/// regresses epoch/revocation continuity, is expired, or is revoked.
pub fn apply_operational_grant_swap(
    input: HotRotationSwapInput<'_>,
) -> core::result::Result<ActiveOperationalGrantSet, HotRotationDenial> {
    let next_grant = input.next_grant;
    let plan = input.expected_plan;

    let has_identity_mismatch = next_grant.grant_id != plan.next_grant_id || next_grant.subject_ref != plan.subject_ref;
    let has_binding_mismatch = next_grant.issuer_ref != plan.issuer_ref || next_grant.scope != plan.scope;
    if has_identity_mismatch || has_binding_mismatch {
        return Err(HotRotationDenial::InvalidGrant(
            "replacement operational grant does not match hot-rotation plan bindings",
        ));
    }
    if next_grant.epoch != plan.next_epoch || next_grant.epoch <= input.current.active_grant.epoch {
        return Err(HotRotationDenial::EpochRegression {
            grant_epoch: next_grant.epoch,
            min_epoch: plan.next_epoch,
        });
    }
    if next_grant.revocation_epoch < plan.carried_revocation_epoch {
        return Err(HotRotationDenial::InvalidGrant("replacement operational grant regressed revocation_epoch"));
    }

    let fsm = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: &next_grant,
        policy: input.policy,
        now_secs: input.now_secs,
        min_epoch: plan.next_epoch,
        revoked_refs: input.revoked_refs,
        cluster_revocation_epoch: plan.carried_revocation_epoch,
    });
    if let Some(denial) = fsm.denial {
        return Err(denial);
    }

    let next_generation = input
        .current
        .generation_epoch
        .checked_add(1)
        .ok_or(HotRotationDenial::InvalidGrant("operational grant generation overflow"))?;
    debug_assert_eq!(next_grant.epoch, plan.next_epoch);
    debug_assert!(next_generation > input.current.generation_epoch);

    Ok(ActiveOperationalGrantSet {
        generation_epoch: next_generation,
        active_grant: next_grant,
        startup_decision: input.current.startup_decision.clone(),
    })
}

/// Inputs for effect-time operational grant admission.
pub struct OperationalEffectAdmissionInput<'a> {
    pub grant_set: &'a ActiveOperationalGrantSet,
    pub policy: &'a UcanHotRotationPolicy,
    pub requested_scope: &'a str,
    pub now_secs: u64,
    pub min_epoch: u64,
    pub revoked_refs: &'a BTreeSet<String>,
    pub cluster_revocation_epoch: u64,
}

/// Reason why effect-time operational admission was denied fail-closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationalEffectDenial {
    StartupProductionBoundDenial,
    OperationalGrantExpired { expired_at_secs: u64, now_secs: u64 },
    OperationalGrantRevoked { target_ref: String },
    ScopeMismatch,
    InvalidOrRegressed(HotRotationDenial),
}

/// Result of effect-time admission under the current operational grant and immutable startup
/// production decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationalEffectDecision {
    Admitted {
        grant_state: OperationalGrantState,
        generation_epoch: u64,
        grant_epoch: u64,
    },
    Denied {
        grant_state: OperationalGrantState,
        reason: OperationalEffectDenial,
    },
}

/// Evaluate whether a protected effect request is admitted at `input.now_secs`.
#[must_use]
pub fn admit_operational_effect(input: &OperationalEffectAdmissionInput<'_>) -> OperationalEffectDecision {
    let report = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: &input.grant_set.active_grant,
        policy: input.policy,
        now_secs: input.now_secs,
        min_epoch: input.min_epoch,
        revoked_refs: input.revoked_refs,
        cluster_revocation_epoch: input.cluster_revocation_epoch,
    });

    if !input.grant_set.startup_decision.is_admitted() {
        return OperationalEffectDecision::Denied {
            grant_state: report.state,
            reason: OperationalEffectDenial::StartupProductionBoundDenial,
        };
    }

    if let Some(denial) = report.denial {
        let reason = match denial {
            HotRotationDenial::GrantRevoked { target_ref } => {
                OperationalEffectDenial::OperationalGrantRevoked { target_ref }
            }
            HotRotationDenial::GrantExpired {
                expired_at_secs,
                now_secs,
            } => OperationalEffectDenial::OperationalGrantExpired {
                expired_at_secs,
                now_secs,
            },
            other => OperationalEffectDenial::InvalidOrRegressed(other),
        };
        return OperationalEffectDecision::Denied {
            grant_state: report.state,
            reason,
        };
    }

    if !is_scope_admitted(ScopeCheck {
        granted: &input.grant_set.active_grant.scope,
        requested: input.requested_scope,
    }) {
        return OperationalEffectDecision::Denied {
            grant_state: report.state,
            reason: OperationalEffectDenial::ScopeMismatch,
        };
    }

    debug_assert!(input.grant_set.startup_decision.is_admitted());
    debug_assert!(report.denial.is_none());
    OperationalEffectDecision::Admitted {
        grant_state: report.state,
        generation_epoch: input.grant_set.generation_epoch,
        grant_epoch: input.grant_set.active_grant.epoch,
    }
}

struct ScopeCheck<'a> {
    granted: &'a str,
    requested: &'a str,
}

fn is_scope_admitted(scope: ScopeCheck<'_>) -> bool {
    let ScopeCheck { granted, requested } = scope;
    if requested.is_empty() || granted.is_empty() {
        return false;
    }
    if granted == requested {
        return true;
    }
    match requested.strip_prefix(granted) {
        Some(rest) => rest.starts_with('/'),
        None => false,
    }
}

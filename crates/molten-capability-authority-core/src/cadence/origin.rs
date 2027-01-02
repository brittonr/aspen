//! Immutable once-per-start committed-policy production decision decoupled from operational
//! UCAN grant hot rotation.
// r[impl molten.authority.zero_downtime_hot_renewal]

use molten_preserves_core::identity::*;

use crate::hot_rotation::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Outcome of the once-per-start committed-policy production admission check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupProductionOutcome {
    /// Startup `source_binding_ref` matched the committed environment policy.
    Admitted,
    /// Startup `source_binding_ref` differed from the committed policy or failed source
    /// verification; the node continues serving only in bound denial for the remainder of the
    /// process lifetime.
    BoundDenial { reason: String },
}

/// Inputs evaluated once at node startup to construct an immutable [`StartupProductionDecision`].
pub struct StartupProductionDecisionInput<'a> {
    pub observed_source_binding_ref: &'a str,
    pub committed_expected_binding_ref: &'a str,
    pub committed_policy_ref: &'a str,
    pub is_signed_source_verified: bool,
}

/// Immutable once-per-start committed-policy production decision.
///
/// Fields are private and no reload or mutation API exists, so operational grant hot rotation can
/// never alter the startup decision:
/// ```compile_fail,E0451
/// use molten_capability_authority_core::cadence::{
///     StartupProductionDecision, StartupProductionOutcome,
/// };
/// let _ = StartupProductionDecision {
///     startup_source_binding_ref: String::new(),
///     committed_policy_ref: String::new(),
///     outcome: StartupProductionOutcome::Admitted,
/// };
/// ```
// r[verify molten.authority.zero_downtime_hot_renewal]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupProductionDecision {
    startup_source_binding_ref: String,
    committed_policy_ref: String,
    outcome: StartupProductionOutcome,
}

impl StartupProductionDecision {
    /// Decide committed-policy production admission once at startup.
    ///
    /// # Errors
    /// Returns [`HotRotationDenial::InvalidGrant`] if any canonical ref is malformed.
    pub fn decide_once_at_startup(
        input: &StartupProductionDecisionInput<'_>,
    ) -> core::result::Result<Self, HotRotationDenial> {
        if validate_ref(input.observed_source_binding_ref).is_err()
            || validate_ref(input.committed_expected_binding_ref).is_err()
            || validate_ref(input.committed_policy_ref).is_err()
        {
            return Err(HotRotationDenial::InvalidGrant(
                "startup source_binding_ref and committed_policy_ref must be canonical blake3 refs",
            ));
        }

        let outcome = if !input.is_signed_source_verified {
            StartupProductionOutcome::BoundDenial {
                reason: String::from("unsigned startup source binding denied by committed policy"),
            }
        } else if input.observed_source_binding_ref != input.committed_expected_binding_ref {
            StartupProductionOutcome::BoundDenial {
                reason: String::from("startup source_binding_ref does not match committed environment policy"),
            }
        } else {
            StartupProductionOutcome::Admitted
        };

        debug_assert!(!input.observed_source_binding_ref.is_empty());
        debug_assert!(!input.committed_policy_ref.is_empty());
        Ok(Self {
            startup_source_binding_ref: String::from(input.observed_source_binding_ref),
            committed_policy_ref: String::from(input.committed_policy_ref),
            outcome,
        })
    }

    #[must_use]
    pub fn startup_source_binding_ref(&self) -> &str {
        &self.startup_source_binding_ref
    }

    #[must_use]
    pub fn committed_policy_ref(&self) -> &str {
        &self.committed_policy_ref
    }

    #[must_use]
    pub fn outcome(&self) -> &StartupProductionOutcome {
        &self.outcome
    }

    #[must_use]
    pub fn is_admitted(&self) -> bool {
        matches!(self.outcome, StartupProductionOutcome::Admitted)
    }
}

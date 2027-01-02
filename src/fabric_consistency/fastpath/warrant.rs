//! The shell binding of the fast-path kernel's base production-admission port.
//!
//! [`RegisteredBaseProduction`] answers `molten_fastpath_core`'s `BaseProductionAdmissionPort`
//! from the live Raft production-admission decision of `admit-live-raft-production-cohort`
//! ([`crate::fabric_consistency::raft::production_admission_decision`]). That decision denies
//! today because no environment policy or operator approval reaches it, so the port denies too.
//! An admitted decision would only make the base receipted: the kernel still denies production
//! acceleration until the acceleration's own production admission exists.

use molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionPort;

type Admission = molten_fastpath_core::acceleration::warrant::BaseProductionAdmission;
type Denial = molten_fastpath_core::acceleration::warrant::BaseProductionDenial;
type Decision = molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision;
type Request<'a> = molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionRequest<'a>;

/// The base production-admission port bound to the registered live Raft engine's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RegisteredBaseProduction;

// r[impl molten.consensus.fast_path_acceleration.production_admission]
impl BaseProductionAdmissionPort for RegisteredBaseProduction {
    /// A decision that cannot be evaluated denies, like a decision that denies.
    fn decide(&self, request: &Request<'_>) -> Admission {
        crate::fabric_consistency::raft::production_admission_decision()
            .map_or(Admission::Denied(Denial::DecisionReceiptUnavailable), |decision| {
                base_production_admission(&decision, request)
            })
    }
}

/// Translate the live Raft decision receipt into the port's answer for `request`.
///
/// The decision covers only the registered `raft` / `live-raft-static-v1` engine, so a request
/// about another base has no receipt. A denying decision denies. An admitting decision becomes a
/// receipt naming the decision, the registry descriptor as the implementation ref, and the
/// decision's own environment; the kernel compares those with the acceleration descriptor.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn base_production_admission(decision: &Decision, request: &Request<'_>) -> Admission {
    let is_decided_engine = request.base.algorithm_profile
        == crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE
        && request.base.implementation_profile == crate::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE;
    if !is_decided_engine {
        return Admission::Denied(Denial::DecisionReceiptUnavailable);
    }
    if !decision.is_admitted() {
        return Admission::Denied(Denial::DecisionDenied);
    }
    debug_assert!(!decision.receipt_ref.is_empty());
    debug_assert!(!decision.descriptor_ref.is_empty());
    Admission::Receipted(molten_fastpath_core::acceleration::warrant::BaseProductionReceipt {
        decision_ref: decision.receipt_ref.clone(),
        base: molten_fastpath_core::acceleration::blueprint::BaseEngineIdentity {
            algorithm_profile: crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE.to_owned(),
            implementation_profile: crate::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE.to_owned(),
            implementation_ref: decision.descriptor_ref.clone(),
        },
        environment_ref: decision.environment.clone(),
    })
}

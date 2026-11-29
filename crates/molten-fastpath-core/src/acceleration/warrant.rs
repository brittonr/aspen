//! The base engine's production-admission decision, taken as an explicit input port.
//!
//! The decision itself belongs to the Cairn change `admit-live-raft-production-cohort`, whose
//! environment-scoped decision receipt binds the exact live Raft implementation, environment,
//! evidence, operator approval, and rollback posture. Until that receipt type lands, the only
//! implementation is [`UnreceiptedBaseProduction`], which always denies. A shell adapter
//! implements [`BaseProductionAdmissionPort`] over the receipt once it exists; this kernel never
//! fabricates one.
//!
//! A receipted base is necessary, not sufficient: production acceleration also needs its own
//! admission (benchmarks, operator approval, rollback), which is unimplemented, so
//! [`crate::acceleration::compose::admit_acceleration`] denies every production selection whatever
//! this port returns.

/// What the port is asked: production admission of this exact base engine in this environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseProductionAdmissionRequest<'a> {
    pub base: &'a crate::acceleration::blueprint::BaseEngineIdentity,
    pub environment_ref: &'a str,
}

/// The receipt facts the fast path checks against its own request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseProductionReceipt {
    pub decision_ref: alloc::string::String,
    pub base: crate::acceleration::blueprint::BaseEngineIdentity,
    pub environment_ref: alloc::string::String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BaseProductionDenial {
    /// No production-admission decision receipt exists for any base engine.
    DecisionReceiptUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseProductionAdmission {
    Denied(BaseProductionDenial),
    Receipted(BaseProductionReceipt),
}

/// Input port for the base production-admission decision receipt of
/// `admit-live-raft-production-cohort`.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub trait BaseProductionAdmissionPort {
    fn decide(&self, request: &BaseProductionAdmissionRequest<'_>) -> BaseProductionAdmission;
}

/// The port binding in force while no decision receipt type exists: every request denies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnreceiptedBaseProduction;

impl BaseProductionAdmissionPort for UnreceiptedBaseProduction {
    fn decide(&self, _request: &BaseProductionAdmissionRequest<'_>) -> BaseProductionAdmission {
        BaseProductionAdmission::Denied(BaseProductionDenial::DecisionReceiptUnavailable)
    }
}

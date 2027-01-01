//! The base engine's production-admission decision, taken as an explicit input port.
//!
//! The decision itself belongs to the Cairn change `admit-live-raft-production-cohort`, whose
//! environment-scoped decision receipt binds the exact live Raft implementation, environment,
//! evidence, operator approval, and rollback posture. The shell adapter
//! `molten::fabric_consistency::fastpath::RegisteredBaseProduction` implements
//! [`BaseProductionAdmissionPort`] over that decision, which denies while no environment policy or
//! operator approval exists. [`UnreceiptedBaseProduction`] is the pure binding with no decision
//! source: it always denies. This kernel never fabricates a receipt.
//!
//! A receipted base is necessary, not sufficient: production acceleration also needs its own
//! verdict ([`crate::acceleration::verdict::decide_production`]: evidence, benchmark
//! verdict, operator approval, rollback), and [`crate::acceleration::compose::admit_acceleration`]
//! feeds that verdict none of them, so it denies every production selection whatever this port
//! returns.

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
    /// No production-admission decision receipt exists for the requested base engine.
    DecisionReceiptUnavailable,
    /// The base engine's production-admission decision receipt denies.
    DecisionDenied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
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

/// The pure binding with no decision source: every request denies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnreceiptedBaseProduction;

impl BaseProductionAdmissionPort for UnreceiptedBaseProduction {
    fn decide(&self, _request: &BaseProductionAdmissionRequest<'_>) -> BaseProductionAdmission {
        BaseProductionAdmission::Denied(BaseProductionDenial::DecisionReceiptUnavailable)
    }
}

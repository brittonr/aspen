//! Coordination control-plane services.
//!
//! This slice keeps coordination mutations in an explicit control-plane state
//! machine. Ordinary actor/data-plane messages do not call into this module;
//! callers must present canonical coordination requests and receive receipts
//! with Raft/control-registry evidence before dataspace facts are reflected.
//!
//! The vocabulary, values, primitive transitions, fencing tokens, receipts, and
//! coordination time core live in the `no_std` kernel `molten-coordination-core`.
//! This shell owns the live node monotonic clock behind the kernel's clock port,
//! the control-registry text screen, and the `Failure` conversion.

mod facade;
#[cfg(test)]
mod golden;
// The live clock and its basis transitions are named so their items do not repeat the module name.
mod pacing;
mod rebasing;
#[cfg(test)]
mod tests;

mod core_types {
    pub use molten_coordination_core::capture::ControlStateSnapshot;
    pub use molten_coordination_core::charter::ControlServiceManifest;
    pub use molten_coordination_core::charter::ControlServiceManifestInput;
    pub use molten_coordination_core::chronology::ControlTimeSample;
    pub use molten_coordination_core::chronology::CoordinationClockPort;
    pub use molten_coordination_core::committed::BarrierState;
    pub use molten_coordination_core::committed::ControlState;
    pub use molten_coordination_core::committed::ControlTokenClaim;
    pub use molten_coordination_core::committed::ElectionState;
    pub use molten_coordination_core::committed::LockState;
    pub use molten_coordination_core::committed::RegistryEntry;
}

mod runtime_types {
    pub use molten_coordination_core::grouped::ControlBatchApplyResult;
    pub use molten_coordination_core::grouped::ControlBatchEnvelope;
    pub use molten_coordination_core::grouped::ControlBatchEnvelopeInput;
    pub use molten_coordination_core::machine::ControlApplyResult;
    pub use molten_coordination_core::machine::ControlFixtureRun;
    pub use molten_coordination_core::mechanics::PrimitiveTransitionResult;
    pub use molten_coordination_core::petition::ControlRequest;
    pub use molten_coordination_core::petition::ControlRequestInput;
    pub use molten_coordination_core::projection::ControlStatusAssertion;
    pub use molten_coordination_core::projection::StatusAssertionInput;
    pub use molten_coordination_core::regime::ControlClockTransition;
    pub use molten_coordination_core::scripted::control_fixture_time_basis_ref;
}

mod receipt_types {
    pub use molten_coordination_core::tally::ApplyReportValueInput;
    pub use molten_coordination_core::tally::ControlApplyReport;
    pub use molten_coordination_core::tokens::FencingToken;
    pub use molten_coordination_core::voucher::ControlReceipt;
    pub use molten_coordination_core::voucher::ReceiptTransitionInput;
    pub use molten_coordination_core::voucher::ReceiptValueInput;
}

mod vocab_bounds {
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_BARRIER_PARTIES;
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_LEASE_TICKS;
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_QUEUE_CAPACITY;
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_RATE_LIMIT;
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SEMAPHORE_CAPACITY;
    pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SERVICE_ID;
    pub use molten_coordination_core::vocab::MAX_COORDINATION_LEASE_TICKS;
    pub use molten_coordination_core::vocab::MAX_COORDINATION_TIME_TICKS;
    pub use molten_coordination_core::vocab::READ_CONSISTENCY_LINEARIZABLE;
    pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_COMMITTED;
    pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_STALE;
}

mod vocab_ops {
    pub use molten_coordination_core::vocab::OP_ACQUIRE;
    pub use molten_coordination_core::vocab::OP_ARRIVE;
    pub use molten_coordination_core::vocab::OP_DEQUEUE;
    pub use molten_coordination_core::vocab::OP_ELECT;
    pub use molten_coordination_core::vocab::OP_ENQUEUE;
    pub use molten_coordination_core::vocab::OP_EXPIRE;
    pub use molten_coordination_core::vocab::OP_READ;
    pub use molten_coordination_core::vocab::OP_REGISTER;
    pub use molten_coordination_core::vocab::OP_RELEASE;
    pub use molten_coordination_core::vocab::OP_RESIGN;
    pub use molten_coordination_core::vocab::OP_UNREGISTER;
}

mod vocab_services {
    pub use molten_coordination_core::vocab::SERVICE_BARRIER;
    pub use molten_coordination_core::vocab::SERVICE_ELECTION;
    pub use molten_coordination_core::vocab::SERVICE_LOCK;
    pub use molten_coordination_core::vocab::SERVICE_QUEUE;
    pub use molten_coordination_core::vocab::SERVICE_RATE_LIMIT;
    pub use molten_coordination_core::vocab::SERVICE_REGISTRY;
    pub use molten_coordination_core::vocab::SERVICE_SEMAPHORE;
}

pub use facade::*;
pub use pacing::CoordinationClock;
pub use pacing::CoordinationClockSeal;
pub use rebasing::recreate_coordination_live_clock;

pub use self::core_types::*;
pub use self::receipt_types::*;
pub use self::runtime_types::*;
pub use self::vocab_bounds::*;
pub use self::vocab_ops::*;
pub use self::vocab_services::*;

/// The live coordination runtime: the kernel state machine sampling the shell's
/// [`CoordinationClock`]. The kernel's constructor and clock basis transition take a
/// [`CoordinationClockSeal`] only this shell issues, so the clock is chosen only by
/// [`new_coordination_runtime`], [`new_coordination_runtime_with_control_group`],
/// [`new_coordination_simulation_runtime`] and [`recreate_coordination_live_clock`].
pub type CoordinationRuntime = molten_coordination_core::machine::ControlRuntime<CoordinationClock>;

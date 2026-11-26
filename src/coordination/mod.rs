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

pub use facade::*;
pub use molten_coordination_core::assertion::CoordinationStatusAssertion;
pub use molten_coordination_core::assertion::StatusAssertionInput;
pub use molten_coordination_core::batch::CoordinationBatchApplyResult;
pub use molten_coordination_core::batch::CoordinationBatchEnvelope;
pub use molten_coordination_core::batch::CoordinationBatchEnvelopeInput;
pub use molten_coordination_core::clock::CoordinationClockTransition;
pub use molten_coordination_core::fixture::coordination_fixture_time_basis_ref;
pub use molten_coordination_core::manifest::CoordinationServiceManifest;
pub use molten_coordination_core::manifest::CoordinationServiceManifestInput;
pub use molten_coordination_core::primitive::PrimitiveTransitionResult;
pub use molten_coordination_core::receipt::CoordinationReceipt;
pub use molten_coordination_core::receipt::ReceiptTransitionInput;
pub use molten_coordination_core::receipt::ReceiptValueInput;
pub use molten_coordination_core::report::ApplyReportValueInput;
pub use molten_coordination_core::report::CoordinationApplyReport;
pub use molten_coordination_core::request::CoordinationRequest;
pub use molten_coordination_core::request::CoordinationRequestInput;
pub use molten_coordination_core::runtime::CoordinationApplyResult;
pub use molten_coordination_core::runtime::CoordinationFixtureRun;
pub use molten_coordination_core::snapshot::CoordinationStateSnapshot;
pub use molten_coordination_core::state::BarrierState;
pub use molten_coordination_core::state::CoordinationState;
pub use molten_coordination_core::state::CoordinationTokenClaim;
pub use molten_coordination_core::state::ElectionState;
pub use molten_coordination_core::state::LockState;
pub use molten_coordination_core::state::RegistryEntry;
pub use molten_coordination_core::time::CoordinationClockPort;
pub use molten_coordination_core::time::CoordinationTimeSample;
pub use molten_coordination_core::tokens::FencingToken;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_BARRIER_PARTIES;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_LEASE_TICKS;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_QUEUE_CAPACITY;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_RATE_LIMIT;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SEMAPHORE_CAPACITY;
pub use molten_coordination_core::vocab::DEFAULT_COORDINATION_SERVICE_ID;
pub use molten_coordination_core::vocab::MAX_COORDINATION_LEASE_TICKS;
pub use molten_coordination_core::vocab::MAX_COORDINATION_TIME_TICKS;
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
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LINEARIZABLE;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_COMMITTED;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_STALE;
pub use molten_coordination_core::vocab::SERVICE_BARRIER;
pub use molten_coordination_core::vocab::SERVICE_ELECTION;
pub use molten_coordination_core::vocab::SERVICE_LOCK;
pub use molten_coordination_core::vocab::SERVICE_QUEUE;
pub use molten_coordination_core::vocab::SERVICE_RATE_LIMIT;
pub use molten_coordination_core::vocab::SERVICE_REGISTRY;
pub use molten_coordination_core::vocab::SERVICE_SEMAPHORE;
pub use pacing::CoordinationClock;
pub use pacing::CoordinationClockSeal;
pub use rebasing::recreate_coordination_live_clock;

/// The live coordination runtime: the kernel state machine sampling the shell's
/// [`CoordinationClock`]. The kernel's constructor and clock basis transition take a
/// [`CoordinationClockSeal`] only this shell issues, so the clock is chosen only by
/// [`new_coordination_runtime`], [`new_coordination_runtime_with_control_group`],
/// [`new_coordination_simulation_runtime`] and [`recreate_coordination_live_clock`].
pub type CoordinationRuntime = molten_coordination_core::runtime::CoordinationRuntime<CoordinationClock>;

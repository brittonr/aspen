//! Pure kernels of the default-off, production-denied consensus acceleration profile.
//!
//! `blueprint` types the acceleration descriptor; `compose` admits it against the running group's
//! exact base engine, and its `berth` binds a service profile to the running Raft replica;
//! `charter` is the extension-owned conflict-classifier contract; `tether` binds both paths to
//! one canonical operation and normalizes outcomes; `ledger` builds bounded canonical evidence;
//! `warrant` is the input port for the base engine's production-admission decision, which always
//! denies today; `verdict` is the acceleration's own fail-closed production-admission decision.
//! `accept` is the replica's durable fast acceptance log, `muster` the coordinator's fast-attempt
//! collector, `recover` the ordered view-change recovery planner and recovery-before-new-view
//! gate, and `helm` routes each operation original-only or fast-attempt from a typed routing
//! profile and bounded telemetry.

pub mod accept;
pub mod blueprint;
pub mod charter;
pub mod compose;
pub mod helm;
pub mod ledger;
pub mod muster;
pub mod recover;
pub mod tether;
pub mod verdict;
pub mod warrant;

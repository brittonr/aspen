//! Pure kernels of the default-off, production-denied consensus acceleration profile.
//!
//! `blueprint` types the acceleration descriptor; `compose` admits it against the running group's
//! exact base engine; `charter` is the extension-owned conflict-classifier contract; `tether` binds
//! both paths to one canonical operation and normalizes outcomes; `warrant` is the input port for
//! the base engine's production-admission decision, which always denies today. `accept` is the
//! replica's durable fast acceptance log, `muster` the coordinator's fast-attempt collector, and
//! `recover` the ordered view-change recovery planner and recovery-before-new-view gate.

pub mod accept;
pub mod blueprint;
pub mod charter;
pub mod compose;
pub mod muster;
pub mod recover;
pub mod tether;
pub mod warrant;

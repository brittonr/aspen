//! Pure kernels of the default-off, production-denied consensus acceleration profile.
//!
//! `blueprint` types the acceleration descriptor; `compose` admits it against the running group's
//! exact base engine, and its `berth` binds a service profile to the running Raft replica;
//! `charter` is the extension-owned conflict-classifier contract; `tether` binds both paths to
//! one canonical operation and normalizes outcomes; `ledger` builds bounded canonical evidence;
//! `warrant` is the input port for the base engine's production-admission decision, which always
//! denies today.

pub mod blueprint;
pub mod charter;
pub mod compose;
pub mod ledger;
pub mod tether;
pub mod warrant;

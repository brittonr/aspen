//! Pure kernels of the default-off, production-denied consensus acceleration profile.
//!
//! `blueprint` types the acceleration descriptor; `compose` admits it against the running group's
//! exact base engine; `charter` is the extension-owned conflict-classifier contract; `tether` binds
//! both paths to one canonical operation and normalizes outcomes; `warrant` is the input port for
//! the base engine's production-admission decision, which always denies today; `helm` routes each
//! operation original-only or fast-attempt from a typed routing profile and bounded telemetry.

pub mod blueprint;
pub mod charter;
pub mod compose;
pub mod helm;
pub mod tether;
pub mod warrant;

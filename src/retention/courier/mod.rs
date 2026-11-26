//! The Iroh live remote-clearance workflow shell: node roots, control-plane sends and loopbacks,
//! and the transport evidence the kernel records as opaque refs and diagnostics.

mod admit;
pub(super) mod dispatch;
mod evidence;
pub(super) mod inputs;
pub(super) mod intake;
pub(super) mod roundtrip;

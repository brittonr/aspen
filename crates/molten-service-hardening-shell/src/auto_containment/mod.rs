//! Imperative capability-gated eBPF auto-containment shell and redacted `ReplayComplete` forensic
//! capsule builder.
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this shell exposes ZERO BPF
//! loader mutation methods and executes quarantine ONLY when the pure `#![no_std]` evaluator in
//! [`molten_service_fsm_core::auto_containment`] returns
//! [`molten_service_fsm_core::auto_containment::ContainmentDecision::QuarantineAndRevoke`] under
//! an active [`molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant`].

#[path = "executor.rs"]
mod executor;
#[path = "model.rs"]
mod model;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[cfg(test)]
#[path = "testsupport.rs"]
mod testsupport;

pub use executor::*;
pub use model::*;

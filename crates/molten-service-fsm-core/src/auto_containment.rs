//! Pure `#![no_std]` continuous Linux eBPF auto-containment policy evaluator and compile-time,
//! non-overridable [`PROTECTED_RESCUE_ALLOWLIST`].
//!
//! # Security Invariants
//! 1. **Compile-time non-overridable rescue allowlist:** [`PROTECTED_RESCUE_ALLOWLIST`] is a
//!    `const` table compiled into this `#![no_std]` core. Runtime policy reloads, manifests, remote
//!    control-plane commands, or Raft updates MUST NOT remove, weaken, or override any entry.
//! 2. **Anti-spoofing match discipline:** Protected rescue exemption NEVER matches on spoofable
//!    process `comm` (`PR_SET_NAME`), `argv[0]`, or bare executable basenames. A target matches
//!    [`PROTECTED_RESCUE_ALLOWLIST`] ONLY when ALL of the following hold simultaneously:
//!    - systemd unit and cgroup v2 path match the compiled entry,
//!    - executable path is a canonical immutable `/nix/store/<store-entry>/...` path with zero path
//!      traversal (`..`), matching the entry's expected immutable binary suffix, AND
//!    - the kernel-observed BLAKE3 binary digest matches the generation-pinned immutable digest for
//!      that rescue entry.
//! 3. **Read-only eBPF boundary & explicit authority:** Raw telemetry alone NEVER grants ambient
//!    mutation authority. Automatic quarantine requires an active, non-expired
//!    [`ContainmentAuthorityGrant`] with `forbids_bpf_loader_mutation == true` and a complete,
//!    uncorrupted observation window.

#[path = "auto_containment/allowlist.rs"]
mod allowlist;
#[path = "auto_containment/checks.rs"]
mod checks;
#[path = "auto_containment/eval.rs"]
mod eval;
#[path = "auto_containment/model.rs"]
mod model;
#[cfg(test)]
#[path = "auto_containment/tests.rs"]
mod tests;

pub use allowlist::CONTAINMENT_ACTION_PLAN_SCHEMA;
pub use allowlist::MAX_CONTAINMENT_REFS;
pub use allowlist::MAX_CONTAINMENT_REVOCATION_SLO_MS;
pub use allowlist::MAX_CONTAINMENT_TEXT_BYTES;
pub use allowlist::PROTECTED_RESCUE_ALLOWLIST;
pub use allowlist::PinnedRescueBinaryDigest;
pub use allowlist::ProtectedRescueEntry;
pub use allowlist::ProtectedUnitMatch;
pub use eval::evaluate_ebpf_containment;
pub use eval::match_verified_protected_rescue;
pub use eval::validate_auto_containment_policy_update;
pub use model::AdmittedAutoContainmentPolicy;
pub use model::AutoContainmentPolicyUpdate;
pub use model::ContainmentActionPlan;
pub use model::ContainmentAuditReason;
pub use model::ContainmentAuthorityGrant;
pub use model::ContainmentDecision;
pub use model::ContainmentPolicyError;
pub use model::EbpfContainmentObservation;
pub use model::EbpfContainmentTriggerKind;
pub use model::EbpfObservationWindowStatus;

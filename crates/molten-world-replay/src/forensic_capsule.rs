//! Redacted `ReplayComplete` forensic capsule capture, deterministic verification, and
//! `molten-retention-core` GC-root pinning adapter for continuous eBPF auto-containment
//! (`Zero-Trust t11`, `t12`).
//!
//! Strictly obeys `linux_ebpf_observability.confidentiality` (zero secrets, private keys,
//! passwords, tokens, bearer credentials, or raw cmdline arguments) and delegates protected-rescue
//! checks directly to `molten_service_fsm_core::auto_containment::match_verified_protected_rescue`
//! (digest-pinned `/nix/store/...` + exact unit + boundary-checked cgroup prefix) so attackers
//! cannot evade forensic capture by naming a transient unit `getty@ttyX` or `serial-getty@x`.
//!
//! Zero inverted dependency on `molten-node-host`: pins directly into
//! `molten_retention_core::continuity_holds::ContinuityRetentionLedger` using its canonical
//! non-constructible `VerifiedRetentionAuthorityWitness`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

mod pin;
mod seal;
mod types;
mod verify;

pub use pin::pin_forensic_capsule_in_ledger;
pub use seal::capture_and_pin_forensic_capsule;
pub use seal::seal_redacted_forensic_capsule;
pub use types::EBPF_CONFIDENTIALITY_CONTRACT_REF;
pub use types::FORENSIC_CAPSULE_RETENTION_CLASS;
pub use types::ForensicCapsuleError;
pub use types::ForensicCapsulePinInput;
pub use types::ForensicCapsuleRetentionPin;
pub use types::ForensicCapsuleSealInput;
pub use types::ForensicRetentionPinPort;
pub use types::PinnedReplayCompleteForensicCapsule;
pub use types::REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL;
pub use types::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA;
pub use types::SealedForensicCapsule;
pub use types::forensic_capsule_hold_name;
pub use verify::verify_forensic_capsule_value;

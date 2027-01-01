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
//! `molten_retention_core::continuity_holds::ContinuityHoldLedger` using its canonical
//! non-constructible `VerifiedRetentionAuthorityWitness`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

mod pin;
mod seal;
mod types;
mod verify;

pub use pin::retain_evidence_bundle_in_ledger;
pub use seal::capture_and_retain_evidence_bundle;
pub use seal::package_redacted_evidence_bundle;
pub use types::EBPF_CONFIDENTIALITY_CONTRACT_REF;
pub use types::EvidenceBundleError;
pub use types::EvidenceBundlePinInput;
pub use types::EvidenceBundleRetentionPin;
pub use types::EvidenceBundleSealInput;
pub use types::FORENSIC_CAPSULE_RETENTION_CLASS;
pub use types::ForensicRetentionPinPort;
pub use types::PinnedPlaybackCompleteEvidenceBundle;
pub use types::REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL;
pub use types::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA;
pub use types::SealedEvidenceBundle;
pub use types::evidence_bundle_hold_name;
pub use verify::check_evidence_bundle_value;

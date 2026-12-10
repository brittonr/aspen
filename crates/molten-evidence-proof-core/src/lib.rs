// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure evidence and proof kernels for Aspen.
//!
//! The crate owns scoped hash-chain evidence (links, the chain index, append, verification,
//! anchors, checkpoints and fork evidence), signed receipts and keyrings, artifact provenance and
//! build verification, requirement traceability with aggregate and layered proof composition,
//! testing-hardening receipts, deterministic drift comparison and state-machine proof traces.
//! It links no filesystem, clock, environment or `preserves` crate code: canonical values are
//! `molten-preserves-core` packed values, the ledger enters through
//! [`lineage::port::ChainArtifactStore`], and lifecycle receipt validation enters through
//! [`prooftrace::StepReceiptVerifier`]. Errors are the typed [`denial::EvidenceError`]; the
//! `molten` shell maps each class to its `Failure`.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[path = "signed/mod.rs"]
pub mod attestation;
#[path = "traceability/mod.rs"]
pub mod conformance;
#[path = "error.rs"]
pub mod denial;
pub mod drift;
pub mod hardening;
#[path = "chain/mod.rs"]
pub mod lineage;
#[path = "provenance/mod.rs"]
pub mod origin;
mod packed;
pub mod prooftrace;
pub mod refs;

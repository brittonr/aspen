//! Retention, custody, pin, and GC planning (`molten::custody`, alias `molten::custody`).
//!
//! The decisions and canonical artifacts live in the `no_std` kernel `molten_retention_core`. This
//! module is its shell: the capability-rooted store behind the kernel read port
//! (`molten_retention_core::port::Store`), every write and its order, candidate bundle export and
//! materialization, the Iroh live remote-clearance workflow, and the fixture. It re-exports the
//! kernel types under their established names and keeps every entry point that takes a `Path` or an
//! `IOValue`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

mod purge;
pub mod erasure_barrier {
    pub use super::purge::*;
}

mod bridge;
mod courier;
mod decoders;
mod encoders;
mod entry;
mod parcel;
mod rehearsal;
mod stockroom;

#[cfg(test)]
mod tests;

mod hold_exports {
    pub use molten_retention_core::holds::anchor::Pin;
    pub use molten_retention_core::holds::anchor::PinInput;
    pub use molten_retention_core::holds::anchor::PinOperation;
    pub use molten_retention_core::holds::judge::Evaluation;
    pub use molten_retention_core::holds::reach::ReferenceIndex;
    pub use molten_retention_core::holds::reach::ReferenceIndexInput;
    pub use molten_retention_core::holds::standing::ClassProfile;
    pub use molten_retention_core::holds::standing::ClassProfileInput;
    pub use molten_retention_core::holds::verdict::Receipt;
    pub use molten_retention_core::holds::verdict::Tombstone;
}

mod peer_exports {
    pub use molten_retention_core::peer::answer::RemoteGcClearanceResponse;
    pub use molten_retention_core::peer::ask::RemoteGcClearanceRequest;
    pub use molten_retention_core::peer::ask::RemoteGcClearanceRequestInput;
    pub use molten_retention_core::peer::intake::RemoteGcClearanceImport;
    pub use molten_retention_core::peer::intake::RemoteGcClearanceImportValueInput;
    pub use molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow;
    pub use molten_retention_core::peer::slip::RemoteGcClearance;
    pub use molten_retention_core::peer::slip::RemoteGcClearanceInput;
    pub use molten_retention_core::review::attest::CandidateBundleVerify;
    pub use molten_retention_core::review::disclosure::CandidateBundleExportProfile;
    pub use molten_retention_core::review::disclosure::CandidateBundleProfile;
    pub use molten_retention_core::review::manifest::CandidateBundle;
}

mod screen_exports {
    pub use molten_retention_core::review::survey::CandidateExplain;
    pub use molten_retention_core::screen::consent::EvidenceAdmission;
    pub use molten_retention_core::screen::consent::EvidenceAdmissionInput;
    pub use molten_retention_core::screen::dossier::DestructiveEvidence;
    pub use molten_retention_core::screen::dossier::destructive_evidence_diagnostics;
    pub use molten_retention_core::screen::dossier::destructive_has_authority;
    pub use molten_retention_core::screen::dossier::destructive_requester_ref;
    pub use molten_retention_core::screen::dossier::validate_destructive_evidence;
    pub use molten_retention_core::screen::gatekeeper::DestructiveAdmission;
}

mod sweep_exports {
    pub use molten_retention_core::sweep::barrier::PlanGate;
    pub use molten_retention_core::sweep::chain::evaluate_gc_lifecycle;
    pub use molten_retention_core::sweep::commit::GcApply;
    pub use molten_retention_core::sweep::draft::GcPlan;
    pub use molten_retention_core::sweep::draft::GcPlanValueInput;
    pub use molten_retention_core::sweep::launch::GcExecutionGate;
    pub use molten_retention_core::sweep::trail::GcAudit;
    pub use molten_retention_core::vocab::*;
}

mod shell_courier_exports {
    pub use super::bridge::ArtifactValue;
    pub use super::courier::dispatch::*;
    pub use super::courier::inputs::*;
    pub use super::courier::intake::*;
    pub use super::courier::roundtrip::*;
    pub use super::decoders::*;
    pub use super::encoders::*;
    pub use super::rehearsal::run_fixture;
    pub use super::stockroom::open_capability_retention_root;
}

mod shell_entry_exports {
    pub use super::entry::clearing::*;
    pub use super::entry::consenting::*;
    pub use super::entry::holding::*;
    pub use super::entry::reading::*;
    pub use super::entry::reviewing::*;
    pub use super::entry::sweeping::*;
    pub use super::parcel::inspection::*;
    pub use super::parcel::shipping::*;
}

pub use self::hold_exports::*;
pub use self::peer_exports::*;
pub use self::screen_exports::*;
pub use self::shell_courier_exports::*;
pub use self::shell_entry_exports::*;
pub use self::sweep_exports::*;

/// The capability-rooted retention store a shell opens once and reuses.
pub type CapabilityRetentionRoot = crate::local_store::RetentionStoreRoot;
/// The GC lifecycle evaluation input under its established facade name.
pub type RetentionGcLifecycleInput<'a> = molten_retention_core::sweep::chain::GcLifecycleInput<'a>;
/// The GC lifecycle decision under its established facade name.
pub type RetentionGcLifecycleDecision = molten_retention_core::sweep::chain::GcLifecycleDecision;

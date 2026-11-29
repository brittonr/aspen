// r[impl molten.project.molten_core_no_std]
// Library builds without the `std` feature are `#![no_std]` + `alloc`; the unit-test harness keeps
// the standard library so test-only helpers stay unchanged across both feature profiles.
#![cfg_attr(not(any(feature = "std", test)), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items that the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles and the
// standalone Octet consumers that mount these modules keep compiling against `std`.
#![cfg_attr(not(any(feature = "std", test)), feature(prelude_import))]
#![cfg_attr(not(any(feature = "std", test)), allow(internal_features))]
#![feature(register_tool)]
#![register_tool(tigerstyle)]

//! Pure Molten boundary cores.
//!
//! This crate intentionally has no filesystem, process, network, clock, Redb,
//! Wasmtime, Steel, Nickel runtime, Iroh, or CLI dependencies. It owns small
//! in-memory decision cores that adapter shells can call before side effects.
//!
//! Without the default `std` feature the crate is `#![no_std]` and uses only `core` and `alloc`.
//! The `std` feature adds `live_binding` and `world_merge` (which depend on `kamacite-core`) and
//! `world_branch_authority` (which depends on `basalt`); those upstream crates still require `std`.

extern crate alloc;

#[cfg(not(any(feature = "std", test)))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
mod no_std_prelude {
    pub(crate) use alloc::borrow::ToOwned;
    pub(crate) use alloc::boxed::Box;
    pub(crate) use alloc::format;
    pub(crate) use alloc::string::String;
    pub(crate) use alloc::string::ToString;
    pub(crate) use alloc::vec;
    pub(crate) use alloc::vec::Vec;
    pub(crate) use core::prelude::rust_2024::*;
}

#[cfg(not(any(feature = "std", test)))]
#[prelude_import]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub mod accumulate;
pub mod addressable_actor;
#[path = "fabric_time/mod.rs"]
mod clockwork;
#[path = "cluster/harness.rs"]
pub mod cluster_harness;
// `codec` republishes the internal `intake` module.
pub mod codec {
    pub use super::intake::*;
}
#[path = "collaborationscope/mod.rs"]
mod tenancy;
// Internal module: tenancy.
pub mod collaboration_scope {
    pub use super::tenancy::*;
}
pub mod committed_stream;
#[path = "compute_capacity/mod.rs"]
mod provisioning;
// Internal module: `provisioning`.
pub mod compute_capacity {
    pub use super::provisioning::*;
}
#[path = "fabric_transport/mod.rs"]
mod conduit;
// `consensus_recovery` republishes the internal `salvage` mount.
#[path = "consensus_recovery/mod.rs"]
mod salvage;
pub mod consensus_recovery {
    pub use super::salvage::*;
}
#[path = "content_store_adapter/mod.rs"]
mod blobgate;
pub mod content_replication;
// Internal module: blobgate.
pub mod content_store_adapter {
    pub use super::blobgate::*;
}
pub mod coordination_delivery;
pub mod dag_sync;
#[path = "stack/mod.rs"]
mod ensemble;
#[cfg(feature = "executable-extents")]
pub mod executable_extent;
#[path = "fabric/mod.rs"]
mod loom;
// `fabric` republishes the internal `loom` module.
pub mod fabric {
    pub use super::loom::*;
}
#[path = "fabric_crypto_identity/mod.rs"]
mod notary;
// Public facade over the internal `notary` module.
pub mod fabric_crypto_identity {
    pub use super::notary::*;
}
// `fabric_durability` republishes the internal `permanence` mount.
#[path = "fabric_durability/mod.rs"]
mod permanence;
pub mod fabric_durability {
    pub use super::permanence::*;
}
pub mod fabric_execution;
#[path = "fabric_membership/mod.rs"]
mod roster;
// Public facade over the internal `roster` module.
pub mod fabric_membership {
    pub use super::roster::*;
}
#[path = "fabric_observability/mod.rs"]
mod monitoring;
// Internal module: `monitoring`.
pub mod fabric_observability {
    pub use super::monitoring::*;
}
#[path = "fabric_simulation/mod.rs"]
mod sandbox;
// `fabric_simulation` republishes the internal `sandbox` module.
pub mod fabric_simulation {
    pub use super::sandbox::*;
}
// Facade for the internal `clockwork` mount.
pub mod fabric_time {
    pub use super::clockwork::*;
}
// Public facade for the internal `conduit` module.
pub mod fabric_transport {
    pub use super::conduit::*;
}
pub mod federation;
#[cfg(feature = "std")]
#[path = "live_binding/mod.rs"]
mod hotswap;
#[path = "codec.rs"]
mod intake;
// Facade for the internal `hotswap` mount.
#[cfg(feature = "std")]
pub mod live_binding {
    pub use super::hotswap::*;
}
#[path = "startup_binding/mod.rs"]
mod candidacy;
#[path = "marble_store/mod.rs"]
mod quarry;
// Internal module: quarry.
pub mod marble_store {
    pub use super::quarry::*;
}
pub mod node_ingress;
pub mod nominal;
pub mod outside_in;
pub mod planning;
pub mod prolly_map;
// `protocol_oracle` republishes the internal `arbiter` mount.
#[path = "protocol_oracle/mod.rs"]
mod arbiter;
pub mod protocol_oracle {
    pub use super::arbiter::*;
}
// `release_dependency` republishes the internal `provenance` module.
mod provenance;
pub mod release_dependency {
    pub use super::provenance::*;
}
// `stack` republishes the internal `ensemble` module.
pub mod stack {
    pub use super::ensemble::*;
}
// Facade for the internal `candidacy` mount.
pub mod startup_binding {
    pub use super::candidacy::*;
}
// Internal module `sysext` holds the system-extension cores; `system_extension` republishes it.
#[path = "system_extension/mod.rs"]
mod sysext;
pub mod system_extension {
    pub use super::sysext::*;
}
#[path = "world_witness/mod.rs"]
mod testimony;
pub mod world_benchmark;
#[cfg(feature = "std")]
pub mod world_branch_authority;
#[path = "worldcommit/mod.rs"]
pub mod world_commit;
pub mod world_distribution;
pub mod world_faults;
pub mod world_head;
#[cfg(feature = "std")]
pub mod world_merge;
pub mod world_operator;
pub mod world_promotion;
pub mod world_replay;
pub mod world_snapshot;
pub mod world_state_oracle;
// Internal module: testimony.
pub mod world_witness {
    pub use super::testimony::*;
}

pub mod prelude {
    pub use crate::codec::CodecIssue;
    pub use crate::codec::DomainArtifactInput;
    pub use crate::codec::DomainArtifactSummary;
    pub use crate::codec::validate_domain_artifact;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::ActivationDecision;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::ActivationFacts;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::AdmissionDecision;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::CodeProfile;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::ConsumerProfile;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::ExtentCodeRootProfile;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::ProducerBundleFacts;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::RemeasuredExtent;
    #[cfg(feature = "executable-extents")]
    pub use crate::executable_extent::admit_code_profile;
    pub use crate::fabric_durability::ownership::CasLease;
    pub use crate::fabric_durability::ownership::CasLeaseDecision;
    pub use crate::fabric_durability::ownership::CasLeaseDecisionInput;
    pub use crate::fabric_durability::ownership::CasLeaseDisposition;
    pub use crate::fabric_durability::ownership::CasLeaseRejection;
    pub use crate::fabric_durability::ownership::MembershipPosture;
    pub use crate::fabric_durability::ownership::decide_cas_lease;
    pub use crate::planning::EffectKind;
    pub use crate::release_dependency::ArchiveReceiptExpectation;
    pub use crate::release_dependency::ArchiveReceiptObservation;
    pub use crate::release_dependency::CanonicalValenceAuthority;
    pub use crate::release_dependency::DependencyExpectation;
    pub use crate::release_dependency::DependencyObservation;
    pub use crate::release_dependency::DiagnosticCode;
    pub use crate::release_dependency::DistributionObservation;
    pub use crate::release_dependency::DistributionProfile;
    pub use crate::release_dependency::EvidenceFileExpectation;
    pub use crate::release_dependency::EvidenceFileObservation;
    pub use crate::release_dependency::ReleaseDependencyInput;
    pub use crate::release_dependency::ReleaseDependencyReport;
    pub use crate::release_dependency::ReleaseDisposition;
    pub use crate::release_dependency::ResolvedPackageIdentity;
    pub use crate::release_dependency::SourceKind;
    pub use crate::release_dependency::TransportPolicy;
    pub use crate::release_dependency::validate_release_dependencies;
    pub use crate::stack::StackEvidenceEnvelope;
    pub use crate::stack::StackEvidenceIssue;
    pub use crate::stack::StackEvidenceMember;
    pub use crate::stack::StackEvidenceRole;
    pub use crate::stack::StackEvidenceSummary;
    pub use crate::stack::ValenceStackAdapterIssue;
    pub use crate::stack::ValenceStackAdapterReport;
    pub use crate::stack::ValenceStackAdapterReportRow;
    pub use crate::stack::ValenceStackAdapterRow;
    pub use crate::stack::default_valence_stack_adapter_rows;
    pub use crate::stack::validate_stack_evidence_envelope;
    pub use crate::stack::validate_valence_stack_adapter;
    pub use crate::world_commit::CapturePlan;
    pub use crate::world_commit::CaptureRequest;
    pub use crate::world_commit::ClosureReport;
    pub use crate::world_commit::ClosureRequest;
    pub use crate::world_commit::RestorePlan;
    pub use crate::world_commit::RootKind;
    pub use crate::world_commit::SnapshotProfile;
    pub use crate::world_commit::SnapshotProfileKind;
    pub use crate::world_commit::WorldCommitCore;
    pub use crate::world_commit::WorldCommitRef;
    pub use crate::world_commit::WorldRootRef;
    pub use crate::world_commit::compare_revision_rechecks;
    pub use crate::world_commit::identify_world_commit;
    pub use crate::world_commit::plan_capture;
    pub use crate::world_commit::plan_restore;
    pub use crate::world_commit::validate_closure;
}

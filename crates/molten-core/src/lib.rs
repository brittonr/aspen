// r[impl molten.project.molten_core_no_std]
// Library builds without the `std` feature are `#![no_std]` + `alloc`; the unit-test harness keeps
// the standard library so test-only helpers stay unchanged across both feature profiles.
#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items that the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles and the
// standalone Octet consumers that mount these modules keep compiling against `std`.
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

//! Pure Molten boundary cores.
//!
//! This crate intentionally has no filesystem, process, network, clock, Redb,
//! Wasmtime, Steel, Nickel runtime, Iroh, or CLI dependencies. It owns small
//! in-memory decision cores that adapter shells can call before side effects.
//!
//! Without the default `std` feature the crate is `#![no_std]` and uses only `core`, `alloc`,
//! and `#![no_std]` dependencies including `kamacite-core` (`fleet_domain_types`). The `std`
//! feature enables `kamacite-core/std` for `live_binding` and `world_merge`, and adds
//! `world_branch_authority` (which depends on `basalt`, still requiring `std`).

extern crate alloc;

#[cfg(not(any(feature = "std", test)))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod no_std_prelude {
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
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub mod accumulate;
pub mod addressable_actor;
pub mod cluster_harness;
#[path = "codec.rs"]
mod wirefmt;
pub mod codec {
    pub use super::wirefmt::*;
}
#[path = "collaboration_scope/mod.rs"]
mod team;
pub mod collaboration_scope {
    pub use super::team::*;
}
pub mod committed_stream;
#[path = "compute_capacity/mod.rs"]
mod headroom;
pub mod compute_capacity {
    pub use super::headroom::*;
}
#[path = "consensus_recovery/mod.rs"]
mod quorumfix;
pub mod consensus_recovery {
    pub use super::quorumfix::*;
}
pub mod content_replication;
#[path = "content_store_adapter/mod.rs"]
mod csa;
pub mod content_store_adapter {
    pub use super::csa::*;
}
pub mod coordination_delivery;
pub mod dag_sync;
#[cfg(feature = "executable-extents")]
#[path = "executable_extent/mod.rs"]
mod exbin;
#[cfg(feature = "executable-extents")]
pub mod executable_extent {
    pub use super::exbin::*;
}
#[path = "fabric/mod.rs"]
mod loom;
pub mod fabric {
    pub(crate) use super::loom::internal::*;
    pub use super::loom::*;
}
#[path = "fabric_crypto_identity/mod.rs"]
mod keystore;
pub mod fabric_crypto_identity {
    pub use super::keystore::*;
}
#[path = "fabric_durability/mod.rs"]
mod persist;
pub mod fabric_durability {
    pub use super::persist::*;
}
pub mod fabric_execution;
#[path = "fabric_membership/mod.rs"]
mod roster;
pub mod fabric_membership {
    pub use super::roster::*;
}
#[path = "fabric_observability/mod.rs"]
mod watchtower;
pub mod fabric_observability {
    pub use super::watchtower::*;
}
#[path = "fabric_simulation/mod.rs"]
mod sim;
pub mod fabric_simulation {
    pub use super::sim::*;
}
#[path = "fabric_time/mod.rs"]
mod chronos;
pub mod fabric_time {
    pub use super::chronos::*;
}
#[path = "fabric_transport/mod.rs"]
mod xport;
pub mod fabric_transport {
    pub use super::xport::*;
}
pub mod federation;
#[path = "fleet_domain_types/mod.rs"]
mod ktypes;
pub mod fleet_domain_types {
    pub use super::ktypes::*;
}
#[cfg(feature = "std")]
#[path = "live_binding/mod.rs"]
mod livepin;
#[cfg(feature = "std")]
pub mod live_binding {
    pub use super::livepin::*;
}
#[path = "marble_store/mod.rs"]
mod vaultdir;
pub mod marble_store {
    pub use super::vaultdir::*;
}
pub mod node_ingress;
pub mod nominal;
pub mod outside_in;
pub mod planning;
pub mod prolly_map;
#[path = "protocol_oracle/mod.rs"]
mod specchk;
pub mod protocol_oracle {
    pub use super::specchk::*;
}
// `release_dependency` republishes the internal `provenance` module.
mod provenance;
pub mod release_dependency {
    pub use super::provenance::*;
}
mod shared;
#[path = "stack/mod.rs"]
mod tier;
pub mod stack {
    pub use super::tier::*;
}
#[path = "startup_binding/mod.rs"]
mod bootpin;
pub mod startup_binding {
    pub use super::bootpin::*;
}
#[path = "store_path.rs"]
mod nixpath;
pub mod store_path {
    pub use super::nixpath::*;
}
#[path = "system_extension/mod.rs"]
mod sysext;
pub mod system_extension {
    pub use super::sysext::*;
}
#[path = "world_witness/mod.rs"]
mod notary;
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
pub mod world_witness {
    pub use super::notary::*;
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

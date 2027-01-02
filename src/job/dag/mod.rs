//! Job DAGs (`molten::workload`, alias `molten::workload`): the `molten` shell over the `no_std`
//! `molten-job-dag-core` kernel.
//!
//! The kernel owns the canonical job records, graph validation, topological planning, routing,
//! request and receipt values, worker records, and remote-execution admission over packed values.
//! This module keeps the public `IOValue` paths: its record types are the kernel's records
//! instantiated with `IOValue`, its builders and parsers convert at the boundary and map kernel
//! refusals to `Failure` with `Failure::from_kernel`, and it binds the kernel's ordering port to
//! Trellis and its selected-sequence port to the registry below. Everything that touches the
//! artifact registry, chunk store, ledger, eval cache, typed storage, node state, Octet gates,
//! remote dataspace, or a process stays here.
//!
//! The selected-sequence registry (`selected/`) and captured Nickel authoring (`authoring/`) are
//! mounted as real submodules via `#[path]`: their source text is hashed into selected stage
//! signatures and job-lowering provenance, so their physical paths stay fixed.

type FilePath = std::path::Path;
type IoValue = preserves::IOValue;
type Failure = crate::failures::Failure;
type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type OrderedSet<T> = std::collections::BTreeSet<T>;
type Record<T> = preserves::Record<T>;
type Result<T, E = Failure> = std::result::Result<T, E>;
type Value<T> = preserves::Value<T>;

#[path = "worker/mod.rs"]
mod agent;
mod blobs;
pub(super) mod bridge;
mod facade;
#[path = "admission/mod.rs"]
mod gating;
#[path = "analysis/mod.rs"]
mod inspect;
#[path = "execution/mod.rs"]
mod launch;
mod registry;
pub(super) mod runner;
mod transfer;

mod core_exports {
    pub use super::agent::couriers::*;
    pub use super::blobs::handlers::*;
    pub use super::bridge::records::*;
    pub use super::facade::delegation::*;
    pub use super::facade::intake::*;
    pub use super::facade::offload::*;
    pub use super::facade::outcomes::*;
    pub use super::facade::summaries::*;
    pub use super::facade::topology::*;
}
mod pipeline_exports {
    pub use super::gating::gatekeeping::*;
    pub use super::inspect::estimates::*;
    pub use super::launch::launches::*;
    pub use super::registry::enrol::*;
    pub use super::registry::lookup::*;
    pub use super::runner::caching::*;
    pub use super::runner::pipeline::*;
    pub use super::transfer::carriage::*;
    pub use super::transfer::landing::*;
}
use self::bridge::fields::*;
pub use self::core_exports::*;
#[cfg(test)]
use self::inspect::framing::*;
pub use self::pipeline_exports::*;

#[cfg(feature = "job-dag-construction")]
#[path = "../authoring/construction.rs"]
mod authoring_construction;
#[path = "../authoring/evaluate.rs"]
mod authoring_evaluate;
#[path = "../authoring/inputs.rs"]
mod authoring_inputs;
#[path = "../authoring/model.rs"]
mod authoring_model;
#[path = "../authoring/lower.rs"]
mod lowered;
#[path = "../selected/registry.rs"]
mod selected_registry;
#[path = "../selected/routing.rs"]
mod steer;

mod authoring_exports {
    #[cfg(feature = "job-dag-construction")]
    pub use super::authoring_construction::*;
    pub use super::authoring_evaluate::lower_captured_nickel_job;
    pub use super::authoring_inputs::CapturedJobModule;
    pub use super::authoring_inputs::CapturedNickelJobInput;
    pub use super::authoring_inputs::JobGraphOrigin;
    pub use super::authoring_inputs::LoweredNickelJob;
    pub use super::selected_registry::SELECTED_SEQUENCE_PROFILE;
    pub use super::selected_registry::StageNodeIdentity;
    pub use super::selected_registry::control_schema;
    pub use super::selected_registry::sequence_schema;
    pub use super::selected_registry::stage_dag_value;
    pub use super::selected_registry::stage_node_value;
    pub use super::selected_registry::stage_signature;
}
pub use self::authoring_exports::*;

#[cfg(test)]
#[path = "../selected/tests.rs"]
mod selected_sequence_tests;
#[cfg(test)]
mod tests;

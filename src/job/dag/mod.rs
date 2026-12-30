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
type MoltenError = crate::failures::Failure;
type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type OrderedSet<T> = std::collections::BTreeSet<T>;
type Record<T> = preserves::Record<T>;
type Result<T, E = MoltenError> = std::result::Result<T, E>;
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

pub use self::agent::couriers::*;
pub use self::blobs::handlers::*;
use self::bridge::fields::*;
pub use self::bridge::records::*;
pub use self::facade::delegation::*;
pub use self::facade::intake::*;
pub use self::facade::offload::*;
pub use self::facade::outcomes::*;
pub use self::facade::summaries::*;
pub use self::facade::topology::*;
pub use self::gating::gatekeeping::*;
pub use self::inspect::estimates::*;
#[cfg(test)]
use self::inspect::framing::*;
pub use self::launch::launches::*;
pub use self::registry::enrol::*;
pub use self::registry::lookup::*;
pub use self::runner::caching::*;
pub use self::runner::pipeline::*;
pub use self::transfer::carriage::*;
pub use self::transfer::landing::*;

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

#[cfg(feature = "job-dag-construction")]
pub use self::authoring_construction::*;
pub use self::authoring_evaluate::lower_captured_nickel_job;
pub use self::authoring_inputs::CapturedJobModule;
pub use self::authoring_inputs::CapturedNickelJobInput;
pub use self::authoring_inputs::JobGraphOrigin;
pub use self::authoring_inputs::LoweredNickelJob;
pub use self::selected_registry::SELECTED_SEQUENCE_PROFILE;
pub use self::selected_registry::selected_control_schema;
pub use self::selected_registry::selected_dag_value;
pub use self::selected_registry::selected_node_value;
pub use self::selected_registry::selected_sequence_schema;
pub use self::selected_registry::selected_stage_signature;

#[cfg(test)]
#[path = "../selected/tests.rs"]
mod selected_sequence_tests;
#[cfg(test)]
mod tests;

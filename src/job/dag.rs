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

#[path = "dag/bridge/convert.rs"]
mod convert;
#[path = "dag/bridge/fields.rs"]
mod fields;
#[path = "dag/bridge/ports.rs"]
mod ports;
#[path = "dag/bridge/records.rs"]
mod records;

#[path = "dag/facade/delegation.rs"]
mod delegation;
#[path = "dag/facade/intake.rs"]
mod intake;
#[path = "dag/facade/offload.rs"]
mod offload;
#[path = "dag/facade/outcomes.rs"]
mod outcomes;
#[path = "dag/facade/summaries.rs"]
mod summaries;
#[path = "dag/facade/topology.rs"]
mod topology;

#[path = "dag/registry/enrol.rs"]
mod enrol;
#[path = "dag/analysis/estimates.rs"]
mod estimates;
#[path = "dag/analysis/framing.rs"]
mod framing;
#[path = "dag/registry/lookup.rs"]
mod lookup;

#[path = "dag/runner/caching.rs"]
mod caching;
#[path = "dag/runner/completion.rs"]
mod completion;
#[path = "dag/runner/emit.rs"]
mod emit;
#[path = "dag/runner/ingest.rs"]
mod ingest;
#[path = "dag/runner/operators.rs"]
mod operators;
#[path = "dag/runner/pipeline.rs"]
mod pipeline;

#[path = "dag/transfer/carriage.rs"]
mod carriage;
#[path = "dag/transfer/landing.rs"]
mod landing;

#[path = "dag/admission/gatekeeping.rs"]
mod gatekeeping;
#[path = "dag/admission/readiness.rs"]
mod readiness;
#[path = "dag/admission/vetting.rs"]
mod vetting;

#[path = "dag/execution/launches.rs"]
mod launches;
#[path = "dag/execution/targeting.rs"]
mod targeting;

#[path = "dag/worker/couriers.rs"]
mod couriers;
#[path = "dag/worker/inspection.rs"]
mod inspection;

#[path = "dag/blobs/handlers.rs"]
mod handlers;

pub use self::caching::*;
pub use self::carriage::*;
pub use self::couriers::*;
pub use self::delegation::*;
pub use self::enrol::*;
pub use self::estimates::*;
use self::fields::*;
#[cfg(test)]
use self::framing::*;
pub use self::gatekeeping::*;
pub use self::handlers::*;
pub use self::intake::*;
pub use self::landing::*;
pub use self::launches::*;
pub use self::lookup::*;
pub use self::offload::*;
pub use self::outcomes::*;
pub use self::pipeline::*;
pub use self::records::*;
pub use self::summaries::*;
pub use self::topology::*;

#[cfg(feature = "job-dag-construction")]
#[path = "authoring/construction.rs"]
mod authoring_construction;
#[path = "authoring/evaluate.rs"]
mod authoring_evaluate;
#[path = "authoring/inputs.rs"]
mod authoring_inputs;
#[path = "authoring/lower.rs"]
mod authoring_lower;
#[path = "authoring/model.rs"]
mod authoring_model;
#[path = "selected/registry.rs"]
mod selected_registry;
#[path = "selected/routing.rs"]
mod selected_routing;

#[cfg(feature = "job-dag-construction")]
pub use self::authoring_construction::*;
#[cfg(test)]
use self::authoring_evaluate::job_evaluator_identity;
pub use self::authoring_evaluate::lower_captured_nickel_job;
pub use self::authoring_inputs::CapturedJobModule;
pub use self::authoring_inputs::CapturedNickelJobInput;
pub use self::authoring_inputs::JobGraphOrigin;
pub use self::authoring_inputs::LoweredNickelJob;
use self::authoring_inputs::MAX_JOB_AUTHORING_BYTES;
#[cfg(test)]
use self::authoring_inputs::bound_job_parameters;
use self::authoring_inputs::captured_source_check;
use self::authoring_inputs::job_nickel_literal;
use self::authoring_lower::lower_job_graph_export;
use self::authoring_model::JobGraphExport;
use self::authoring_model::parse_graph_export;
pub use self::selected_registry::SELECTED_SEQUENCE_PROFILE;
pub use self::selected_registry::selected_control_schema;
pub use self::selected_registry::selected_dag_value;
pub use self::selected_registry::selected_node_value;
use self::selected_registry::selected_operation;
use self::selected_registry::selected_ports;
pub use self::selected_registry::selected_sequence_schema;
pub use self::selected_registry::selected_stage_signature;
use self::selected_registry::validate_selected_graph;
use self::selected_registry::validate_selected_port_metadata;
use self::selected_routing::count_selected_final_values;
use self::selected_routing::execute_selected_stage;
use self::selected_routing::gather_selected_inputs;
#[cfg(test)]
use self::selected_routing::selected_output_values;
use self::selected_routing::validate_selected_current;
use self::selected_routing::validate_selected_output_roots;
use self::selected_routing::validate_selected_outputs;

#[cfg(test)]
#[path = "selected/tests.rs"]
mod selected_sequence_tests;
#[cfg(test)]
#[path = "dag/tests/mod.rs"]
mod tests;

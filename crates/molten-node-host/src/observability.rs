//! Structured JSON telemetry sink, capability-gated OpenMetrics `/metrics`, non-blocking OTLP
//! exporter, continuous bounded Linux eBPF host-observation stream, authenticated
//! `molten/observe/1` subscriptions, and flight recorder for Aspen nodes.
//!
//! Zero external serialization dependencies: preserves the strict `molten-node-host` crate
//! boundary while guaranteeing deterministic output and fail-closed authorization.

#[path = "observability/codec/capsule.rs"]
mod archive;
#[path = "observability/flight_recorder/mod.rs"]
mod blackbox;
#[path = "observability/metrics_handler/mod.rs"]
mod endpoint;
#[path = "observability/priority_revocation/mod.rs"]
mod evict;
#[path = "observability/export/prometheus.rs"]
mod exposition;
#[path = "observability/observe_stream/mod.rs"]
mod feed;
#[path = "observability/fence/grant.rs"]
mod gate;
#[path = "observability/export/telemetry.rs"]
mod log;
#[path = "observability/ebpf_stream/mod.rs"]
mod sensor;
#[path = "observability/otlp.rs"]
mod wire;

#[cfg(test)]
#[path = "observability/suite/observe.rs"]
mod c6feedtests;
#[cfg(test)]
#[path = "observability/suite/core.rs"]
mod tests;
#[cfg(test)]
mod tests_c6_telemetry;

pub use archive::*;
pub use blackbox::*;
pub use endpoint::*;
pub use evict::*;
pub use exposition::*;
pub use feed::*;
pub use gate::*;
pub use log::*;
pub use sensor::*;
pub use wire::*;

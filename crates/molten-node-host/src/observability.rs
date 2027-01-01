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

pub use archive::decode_capsule_text;
pub use archive::encode_capsule_text;
pub use blackbox::CapsuleCaptureRequest;
pub use blackbox::EffectExportability;
pub use blackbox::FlightRecorder;
pub use blackbox::FlightRecorderError;
pub use blackbox::SCOPE_TRACE_CAPTURE_DIAGNOSTIC;
pub use blackbox::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE;
pub use blackbox::make_capsule_effect;
pub use blackbox::make_complete_capsule_closure;
pub use blackbox::open_offline_time_travel_in_empty_root;
pub use blackbox::parse_capture_scope;
pub use endpoint::MetricsHandlerError;
pub use endpoint::MetricsScrapeHandler;
pub use endpoint::OBSERVE_METRICS_SCRAPE_SCOPE;
pub use endpoint::OPENMETRICS_CONTENT_TYPE;
pub use endpoint::OpenMetricsSample;
pub use endpoint::OpenMetricsScrapeResponse;
pub use endpoint::validate_unicast_bind_addr;
pub use evict::EnforcementInput;
pub use evict::MAX_TRACKED_REVOKED_CAPABILITIES;
pub use evict::ObservePriorityRevocationLane;
pub use evict::PRIORITY_REVOCATION_SLO_MS;
pub use evict::PriorityRevocationDirective;
pub use evict::PriorityRevocationLaneError;
pub use evict::RevocationEnforcementOutcome;
pub use evict::RevokedCapabilityRecord;
pub use evict::SCOPE_PRIORITY_REVOCATION;
pub use exposition::MetricsSnapshot;
pub use exposition::RaftRoleMetric;
pub use exposition::ScrapeAuthError;
pub use exposition::ScrapeAuthPolicy;
pub use exposition::ScrapeCapability;
pub use exposition::render_prometheus_metrics;
pub use exposition::render_prometheus_metrics_with_compute;
pub use feed::MAX_WATCHER_QUEUE_FRAMES;
pub use feed::OBSERVE_PROTOCOL_ALPN;
pub use feed::ObserveFrame;
pub use feed::ObserveStreamHub;
pub use feed::ObserveStreamKind;
pub use feed::PublishOutcome;
pub use feed::SCOPE_ACTOR_INSPECT;
pub use feed::SCOPE_CLUSTER_TOP;
pub use feed::SCOPE_DATASPACE_WATCH;
pub use gate::ObserveGrant;
pub use gate::ObserveGrantFence;
pub use gate::ObserveStreamError;
pub use log::BufferedTelemetrySink;
pub use log::StderrJsonSink;
pub use log::TelemetryEvent;
pub use log::TelemetryLevel;
pub use log::TelemetrySink;
pub use sensor::EbpfFrameInput;
pub use sensor::EbpfGapWatermark;
pub use sensor::EbpfIngestOutcome;
pub use sensor::EbpfStreamGapReason;
pub use sensor::EbpfStreamState;
pub use sensor::LinuxObservationStream;
pub use sensor::MAX_EBPF_GAP_WATERMARKS;
pub use sensor::MAX_EBPF_RETAINED_PROJECTIONS;
pub use wire::InMemoryOtlpSink;
pub use wire::MAX_OTLP_QUEUE_CAPACITY;
pub use wire::NonBlockingOtlpExporter;
pub use wire::OtlpDropAccounting;
pub use wire::OtlpEnqueueOutcome;
pub use wire::OtlpExportError;
pub use wire::OtlpFlushReport;
pub use wire::OtlpSinkPort;
pub use wire::OtlpSpanRecord;
pub use wire::TurnCauseSpanInput;
pub use wire::UnreachableOtlpSink;

/// Strict upper bound on rendered Prometheus exposition text (64 KiB).
pub const MAX_PROMETHEUS_EXPOSITION_BYTES: usize = 65_536;
/// Maximum number of JSON telemetry events retained in a [`BufferedTelemetrySink`].
pub const MAX_TELEMETRY_BUFFER_EVENTS: usize = 4_096;
/// Default required capability scope for Prometheus metrics scraping.
pub const DEFAULT_METRICS_SCRAPE_SCOPE: &str = "metrics:read";

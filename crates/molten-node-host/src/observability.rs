//! Structured JSON telemetry sink, capability-gated OpenMetrics `/metrics`, non-blocking OTLP
//! exporter, continuous bounded Linux eBPF host-observation stream, authenticated
//! `molten/observe/1` subscriptions, and flight recorder for Aspen nodes.
//!
//! Zero external serialization dependencies: preserves the strict `molten-node-host` crate
//! boundary while guaranteeing deterministic output and fail-closed authorization.

mod capsule_codec;
mod ebpf_stream;
mod flight_recorder;
mod grant_fence;
mod metrics_handler;
mod observe_stream;
mod otlp;
mod priority_revocation;
mod prometheus;
mod telemetry;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_c6_observe;
#[cfg(test)]
mod tests_c6_telemetry;

pub use capsule_codec::decode_capsule_text;
pub use capsule_codec::encode_capsule_text;
pub use ebpf_stream::EbpfFrameInput;
pub use ebpf_stream::EbpfGapWatermark;
pub use ebpf_stream::EbpfIngestOutcome;
pub use ebpf_stream::EbpfStreamGapReason;
pub use ebpf_stream::EbpfStreamState;
pub use ebpf_stream::LinuxHostObservationStream;
pub use ebpf_stream::MAX_EBPF_GAP_WATERMARKS;
pub use ebpf_stream::MAX_EBPF_RETAINED_PROJECTIONS;
pub use flight_recorder::CapsuleCaptureRequest;
pub use flight_recorder::FlightRecorder;
pub use flight_recorder::FlightRecorderError;
pub use flight_recorder::SCOPE_TRACE_CAPTURE_DIAGNOSTIC;
pub use flight_recorder::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE;
pub use flight_recorder::make_capsule_effect;
pub use flight_recorder::make_complete_capsule_closure;
pub use flight_recorder::open_offline_time_travel_in_empty_root;
pub use flight_recorder::parse_capture_scope;
pub use grant_fence::ObserveGrant;
pub use grant_fence::ObserveGrantFence;
pub use grant_fence::ObserveStreamError;
pub use metrics_handler::MetricsHandlerError;
pub use metrics_handler::MetricsScrapeHandler;
pub use metrics_handler::OBSERVE_METRICS_SCRAPE_SCOPE;
pub use metrics_handler::OPENMETRICS_CONTENT_TYPE;
pub use metrics_handler::OpenMetricsSample;
pub use metrics_handler::OpenMetricsScrapeResponse;
pub use metrics_handler::validate_unicast_bind_addr;
pub use observe_stream::MAX_WATCHER_QUEUE_FRAMES;
pub use observe_stream::OBSERVE_PROTOCOL_ALPN;
pub use observe_stream::ObserveFrame;
pub use observe_stream::ObserveStreamHub;
pub use observe_stream::ObserveStreamKind;
pub use observe_stream::PublishOutcome;
pub use observe_stream::SCOPE_ACTOR_INSPECT;
pub use observe_stream::SCOPE_CLUSTER_TOP;
pub use observe_stream::SCOPE_DATASPACE_WATCH;
pub use otlp::InMemoryOtlpSink;
pub use otlp::MAX_OTLP_QUEUE_CAPACITY;
pub use otlp::NonBlockingOtlpExporter;
pub use otlp::OtlpDropAccounting;
pub use otlp::OtlpEnqueueOutcome;
pub use otlp::OtlpExportError;
pub use otlp::OtlpFlushReport;
pub use otlp::OtlpSinkPort;
pub use otlp::OtlpSpanRecord;
pub use otlp::UnreachableOtlpSink;
pub use priority_revocation::HostEnforcementInput;
pub use priority_revocation::HostRevocationEnforcementOutcome;
pub use priority_revocation::MAX_TRACKED_REVOKED_CAPABILITIES;
pub use priority_revocation::ObservePriorityRevocationLane;
pub use priority_revocation::PRIORITY_REVOCATION_SLO_MS;
pub use priority_revocation::PriorityRevocationDirective;
pub use priority_revocation::PriorityRevocationLaneError;
pub use priority_revocation::RevokedCapabilityRecord;
pub use priority_revocation::SCOPE_PRIORITY_REVOCATION;
pub use prometheus::NodeMetricsSnapshot;
pub use prometheus::RaftRoleMetric;
pub use prometheus::ScrapeAuthError;
pub use prometheus::ScrapeAuthPolicy;
pub use prometheus::ScrapeCapability;
pub use prometheus::render_prometheus_metrics;
pub use prometheus::render_prometheus_metrics_with_compute;
pub use telemetry::BufferedTelemetrySink;
pub use telemetry::StderrJsonSink;
pub use telemetry::TelemetryEvent;
pub use telemetry::TelemetryLevel;
pub use telemetry::TelemetrySink;

/// Strict upper bound on rendered Prometheus exposition text (64 KiB).
pub const MAX_PROMETHEUS_EXPOSITION_BYTES: usize = 65_536;
/// Maximum number of JSON telemetry events retained in a [`BufferedTelemetrySink`].
pub const MAX_TELEMETRY_BUFFER_EVENTS: usize = 4_096;
/// Default required capability scope for Prometheus metrics scraping.
pub const DEFAULT_METRICS_SCRAPE_SCOPE: &str = "metrics:read";

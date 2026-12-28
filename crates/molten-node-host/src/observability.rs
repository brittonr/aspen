//! Structured JSON telemetry sink and capability-gated, bounded Prometheus text exposition
//! formatter for Aspen nodes.
//!
//! Zero external serialization dependencies: preserves the strict `molten-node-host` crate
//! boundary while guaranteeing deterministic output and fail-closed scrape authorization.

mod prometheus;
mod telemetry;

#[cfg(test)]
mod tests;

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

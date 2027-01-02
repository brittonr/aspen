//! Structured single-line JSON telemetry events and sink implementations.

use std::io::Write as _;

/// Strict upper bound on rendered Prometheus exposition text (64 KiB).
pub const MAX_PROMETHEUS_EXPOSITION_BYTES: usize = 65_536;
/// Maximum number of JSON telemetry events retained in a [`BufferedTelemetrySink`].
pub const MAX_TELEMETRY_BUFFER_EVENTS: usize = 4_096;
/// Default required capability scope for Prometheus metrics scraping.
pub const DEFAULT_METRICS_SCRAPE_SCOPE: &str = "metrics:read";

/// Structured telemetry severity level.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum TelemetryLevel {
    Info,
    Warn,
    Error,
}

impl TelemetryLevel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Structured, deterministic telemetry event rendered as a single JSON line.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct TelemetryEvent {
    pub timestamp_ms: u64,
    pub level: TelemetryLevel,
    pub component: String,
    pub event: String,
    pub fields: std::collections::BTreeMap<String, String>,
}

impl TelemetryEvent {
    /// Create a structured telemetry event with deterministic field ordering.
    #[must_use]
    pub fn new(
        timestamp_ms: u64,
        level: TelemetryLevel,
        component: impl Into<String>,
        event: impl Into<String>,
    ) -> Self {
        Self {
            timestamp_ms,
            level,
            component: component.into(),
            event: event.into(),
            fields: std::collections::BTreeMap::new(),
        }
    }

    /// Attach a key-value field to this telemetry event.
    #[must_use]
    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }

    /// Format this event as a single-line canonical JSON object (no trailing newline).
    #[must_use]
    pub fn to_json_line(&self) -> String {
        let mut out = String::with_capacity(160);
        out.push_str("{\"ts_ms\":");
        out.push_str(&self.timestamp_ms.to_string());
        out.push_str(",\"level\":\"");
        out.push_str(self.level.as_str());
        out.push_str("\",\"component\":\"");
        out.push_str(&escape_json_str(&self.component));
        out.push_str("\",\"event\":\"");
        out.push_str(&escape_json_str(&self.event));
        out.push_str("\",\"fields\":{");
        for (idx, (key, val)) in self.fields.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_str(&escape_json_str(key));
            out.push_str("\":\"");
            out.push_str(&escape_json_str(val));
            out.push('"');
        }
        out.push_str("}}");
        debug_assert!(out.starts_with("{\"ts_ms\":"));
        debug_assert!(out.ends_with("}}"));
        out
    }
}

/// Sink for structured JSON telemetry events (replaces silent dropped logs).
pub trait TelemetrySink: Send + Sync {
    /// Emit one structured telemetry event.
    ///
    /// # Errors
    /// Returns an I/O error if writing to the underlying sink fails.
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()>;
}

/// Production structured JSON-line telemetry sink writing explicitly to `stderr`.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Default)]
pub struct StderrJsonSink;

impl TelemetrySink for StderrJsonSink {
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()> {
        let line = event.to_json_line();
        let mut stderr = std::io::stderr().lock();
        stderr.write_all(line.as_bytes())?;
        stderr.write_all(b"\n")?;
        stderr.flush()
    }
}

/// Bounded in-memory JSON-line telemetry sink for deterministic testing and inspection.
#[derive(Debug)]
pub struct BufferedTelemetrySink {
    max_events: usize,
    lines: std::sync::Mutex<std::collections::VecDeque<String>>,
}

impl Default for BufferedTelemetrySink {
    fn default() -> Self {
        Self::new(MAX_TELEMETRY_BUFFER_EVENTS as u64)
    }
}

impl BufferedTelemetrySink {
    /// Construct a bounded telemetry buffer retaining at most `max_events` lines (clamped to
    /// `1..=MAX_TELEMETRY_BUFFER_EVENTS`).
    #[must_use]
    pub fn new(max_events: u64) -> Self {
        let bounded = usize::try_from(max_events)
            .unwrap_or(MAX_TELEMETRY_BUFFER_EVENTS)
            .clamp(1, MAX_TELEMETRY_BUFFER_EVENTS);
        Self {
            max_events: bounded,
            lines: std::sync::Mutex::new(std::collections::VecDeque::with_capacity(bounded.min(64))),
        }
    }

    /// Snapshot all currently buffered JSON telemetry lines in chronological order.
    #[must_use]
    pub fn snapshot(&self) -> Vec<String> {
        match self.lines.lock() {
            Ok(guard) => guard.iter().cloned().collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl TelemetrySink for BufferedTelemetrySink {
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()> {
        let line = event.to_json_line();
        let mut guard = self.lines.lock().map_err(|_| std::io::Error::other("telemetry sink lock poisoned"))?;
        while guard.len() >= self.max_events {
            let _evicted = guard.pop_front();
        }
        guard.push_back(line);
        Ok(())
    }
}

fn escape_json_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            other => out.push(other),
        }
    }
    out
}

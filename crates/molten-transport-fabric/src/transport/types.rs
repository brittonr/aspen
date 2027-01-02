mod control;
mod telemetry;
mod vocab;

pub use self::control::*;
pub use self::telemetry::*;
pub use self::vocab::*;
use super::*;

pub(super) const MIN_GENERATION: u64 = 1;
pub(super) const MAX_GENERATION: u64 = u64::MAX.saturating_sub(1);
pub(super) const MAX_ALPN_BYTES: usize = 64;
pub(super) const MAX_HANDLER_KIND_BYTES: usize = 64;
pub(super) const MAX_REF_COUNT: usize = 64;
pub(super) const MAX_DIAGNOSTICS: usize = 64;
pub(super) const MAX_SESSION_FRAMES: u64 = 4_096;
pub(super) const MAX_FRAME_BYTES: u64 = 1_048_576;
pub(super) const MIN_FRAME_BYTES: u64 = 1;
pub(super) const MAX_SERVICE_ID_BYTES: usize = 128;
pub(super) const MAX_OPERATION_ID_BYTES: usize = 128;
pub(super) const MAX_NETWORK_OBSERVATIONS: usize = 64;
pub(super) const MAX_METRIC_SAMPLES: usize = 256;
pub(super) const MAX_METRIC_LABELS: usize = 16;
pub(super) const MAX_METRIC_NAME_BYTES: usize = 128;
pub(super) const MAX_METRIC_LABEL_BYTES: usize = 128;
pub(super) const MAX_OPENMETRICS_BYTES: usize = 65_536;
pub(super) const MAX_WATCHER_ITEMS: usize = 32;
pub(super) const MAX_PORT_DURATION_SECONDS: u64 = 86_400;
pub(super) const MIN_PORT_NUMBER: u64 = 1;
pub(super) const MAX_PORT_NUMBER: u64 = 65_535;
pub(super) const DEFAULT_ROUTER_DRAIN_POLICY: &str = "bounded-drain";
pub(super) const DEFAULT_LIMIT_PROFILE: &str = "iroh-framed-envelope-default-v1";
pub(super) const DEFAULT_NODE_CONTROL_OWNER: &str = "node-runtime";
pub(super) const DEFAULT_NODE_CONTROL_HANDLER_PROFILE: &str = "node-control-v1";
pub(super) const DEFAULT_NODE_CONTROL_SYMBOL: &str = "node-control";
pub(super) const DEFAULT_NODE_CONTROL_LIFECYCLE: &str = "active";
pub(super) const EVIDENCE_ONLY_CAVEAT: &str = "evidence-only: does not grant authority, policy, resource, provenance, source-gate, retention, transport-correctness, or deterministic replay trust";

const _: () = assert!(MIN_GENERATION > 0);
const _: () = assert!(MAX_ALPN_BYTES > 0);
const _: () = assert!(MAX_HANDLER_KIND_BYTES > 0);
const _: () = assert!(MAX_REF_COUNT > 0);
const _: () = assert!(MAX_DIAGNOSTICS > 0);
const _: () = assert!(MAX_SESSION_FRAMES > 0);
const _: () = assert!(MAX_FRAME_BYTES > MIN_FRAME_BYTES);
const _: () = assert!(MAX_METRIC_LABELS > 0);
const _: () = assert!(MAX_OPENMETRICS_BYTES > 0);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DiagnosticLog {
    pub(super) values: Vec<String>,
}

impl DiagnosticLog {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, String> {
        self.values.iter()
    }

    pub(super) fn into_values(self) -> Vec<String> {
        self.values
    }

    fn push(&mut self, diagnostic: impl Into<String>) -> molten_node_host::error::Result<()> {
        let next = self
            .values
            .len()
            .checked_add(1)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("diagnostic count overflow"))?;
        validate_bounded_value_count(BoundedCount {
            actual: next,
            max_items: MAX_DIAGNOSTICS,
            label: "diagnostic",
        })?;
        self.values.push(diagnostic.into());
        Ok(())
    }
}

pub(super) trait DiagnosticSink {
    fn push_bounded(&mut self, diagnostic: String) -> molten_node_host::error::Result<()>;
}

impl DiagnosticSink for DiagnosticLog {
    fn push_bounded(&mut self, diagnostic: String) -> molten_node_host::error::Result<()> {
        self.push(diagnostic)
    }
}

impl DiagnosticSink for Vec<String> {
    fn push_bounded(&mut self, diagnostic: String) -> molten_node_host::error::Result<()> {
        let next = self
            .len()
            .checked_add(1)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("diagnostic count overflow"))?;
        validate_bounded_value_count(BoundedCount {
            actual: next,
            max_items: MAX_DIAGNOSTICS,
            label: "diagnostic",
        })?;
        self.push(diagnostic);
        Ok(())
    }
}

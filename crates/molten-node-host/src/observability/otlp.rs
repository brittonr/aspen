//! Non-blocking bounded OTLP span exporter with cross-node [`CausalParentRef`] -> W3C
//! `traceparent` propagation, [`RedactionPolicy`] scrubbing, and explicit drop accounting.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]

/// Hard upper bound on queued OTLP spans held in memory.
pub const MAX_OTLP_QUEUE_CAPACITY: usize = 4_096;

/// One bounded, scrubbed OTLP telemetry span with optional cross-node causal correlation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtlpSpanRecord {
    pub span_name: String,
    pub node_id: String,
    pub actor: String,
    pub actor_incarnation_id: Option<String>,
    pub actor_generation: Option<u64>,
    pub causal_parent_ref: Option<molten_dataspace_core::journal::CausalParentRef>,
    pub w3c_traceparent: Option<String>,
    pub timestamp_ms: u64,
    pub attributes: Vec<(String, String)>,
}

/// Inputs for constructing an [`OtlpSpanRecord`] from a [`RuntimeTurnCause`].
pub struct TurnCauseSpanInput<'a> {
    pub span_name: String,
    pub node_id: String,
    pub actor: String,
    pub cause: &'a molten_dataspace_core::journal::RuntimeTurnCause,
    pub timestamp_ms: u64,
    pub attributes: Vec<(String, String)>,
}

impl OtlpSpanRecord {
    /// Construct an OTLP span correlated to a [`RuntimeTurnCause`], mapping any
    /// [`CausalParentRef`] to a canonical W3C `traceparent` header.
    #[must_use]
    pub fn from_turn_cause(input: TurnCauseSpanInput<'_>) -> Self {
        let incarnation = input.cause.actor_incarnation();
        let causal_parent_ref = input.cause.causal_parent_ref();
        let w3c_traceparent = causal_parent_ref
            .and_then(|parent| parent.to_w3c_traceparent(molten_dataspace_core::journal::TraceSampling::Sampled).ok());
        Self {
            span_name: input.span_name,
            node_id: input.node_id,
            actor: input.actor,
            actor_incarnation_id: incarnation.map(|inc| String::from(inc.incarnation_id())),
            actor_generation: incarnation.map(molten_dataspace_core::journal::ActorIncarnation::generation),
            causal_parent_ref,
            w3c_traceparent,
            timestamp_ms: input.timestamp_ms,
            attributes: input.attributes,
        }
    }
}

/// Failure reported by an OTLP collector sink.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OtlpExportError {
    CollectorUnreachable(String),
    RejectedByCollector(String),
}

impl core::fmt::Display for OtlpExportError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::CollectorUnreachable(reason) => write!(formatter, "OTLP collector unreachable: {reason}"),
            Self::RejectedByCollector(reason) => write!(formatter, "OTLP collector rejected batch: {reason}"),
        }
    }
}

impl core::error::Error for OtlpExportError {}

/// Port implemented by live or test OTLP collector sinks.
pub trait OtlpSinkPort: Send + Sync {
    /// Export one bounded batch of scrubbed OTLP spans.
    ///
    /// # Errors
    /// Returns [`OtlpExportError`] if the collector is unreachable or rejects the batch.
    fn export_batch(&self, spans: &[OtlpSpanRecord]) -> Result<(), OtlpExportError>;
}

/// In-memory OTLP sink capturing exported spans for deterministic inspection and testing.
#[derive(Debug, Default)]
pub struct InMemoryOtlpSink {
    exported: std::sync::Mutex<Vec<OtlpSpanRecord>>,
}

impl InMemoryOtlpSink {
    #[must_use]
    pub fn snapshot(&self) -> Vec<OtlpSpanRecord> {
        match self.exported.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

impl OtlpSinkPort for InMemoryOtlpSink {
    fn export_batch(&self, spans: &[OtlpSpanRecord]) -> Result<(), OtlpExportError> {
        let mut guard = self
            .exported
            .lock()
            .map_err(|_| OtlpExportError::CollectorUnreachable(String::from("in-memory sink lock poisoned")))?;
        guard.extend_from_slice(spans);
        Ok(())
    }
}

/// Deterministic fault-injection OTLP sink simulating an unreachable collector.
#[derive(Debug, Clone)]
pub struct UnreachableOtlpSink {
    pub reason: String,
}

impl OtlpSinkPort for UnreachableOtlpSink {
    fn export_batch(&self, _spans: &[OtlpSpanRecord]) -> Result<(), OtlpExportError> {
        Err(OtlpExportError::CollectorUnreachable(self.reason.clone()))
    }
}

/// Explicit drop and export counters maintained by [`NonBlockingOtlpExporter`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OtlpDropAccounting {
    pub enqueued_total: u64,
    pub exported_total: u64,
    pub dropped_queue_full: u64,
    pub dropped_collector_unreachable: u64,
    pub redacted_attributes_total: u64,
    pub queued_depth: u64,
}

/// Outcome of one non-blocking enqueue into [`NonBlockingOtlpExporter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtlpEnqueueOutcome {
    Enqueued,
    EnqueuedAfterDroppingOldest,
}

/// Result of one non-blocking batch flush against an [`OtlpSinkPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtlpFlushReport {
    pub attempted: u64,
    pub exported: u64,
    pub dropped_unreachable: u64,
    pub collector_error: Option<OtlpExportError>,
}

#[derive(Debug)]
struct ExporterState {
    queue: std::collections::VecDeque<OtlpSpanRecord>,
    accounting: OtlpDropAccounting,
}

/// Fixed-capacity, drop-oldest, non-blocking OTLP exporter with mandatory [`RedactionPolicy`]
/// scrubbing and explicit drop accounting so collector outages never stall node execution.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
#[derive(Debug)]
pub struct NonBlockingOtlpExporter {
    max_spans: usize,
    redaction: molten_core::fabric_observability::RedactionPolicy,
    state: std::sync::Mutex<ExporterState>,
}

impl NonBlockingOtlpExporter {
    /// Construct a bounded non-blocking OTLP exporter with ring bound clamped to
    /// `1..=MAX_OTLP_QUEUE_CAPACITY`.
    #[must_use]
    pub fn new(max_spans: u64, redaction: molten_core::fabric_observability::RedactionPolicy) -> Self {
        let bounded = usize::try_from(max_spans).unwrap_or(MAX_OTLP_QUEUE_CAPACITY).clamp(1, MAX_OTLP_QUEUE_CAPACITY);
        Self {
            max_spans: bounded,
            redaction,
            state: std::sync::Mutex::new(ExporterState {
                queue: std::collections::VecDeque::with_capacity(bounded.min(64)),
                accounting: OtlpDropAccounting::default(),
            }),
        }
    }

    /// Scrub `span` attributes with [`RedactionPolicy`] and enqueue it without ever blocking.
    ///
    /// When the bounded queue is full, drops the oldest span and increments
    /// `dropped_queue_full`.
    #[must_use]
    pub fn enqueue(&self, mut span: OtlpSpanRecord) -> OtlpEnqueueOutcome {
        let scrubbed = self.redaction.redact_attributes(&span.attributes);
        span.attributes = scrubbed.attributes;

        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.accounting.redacted_attributes_total =
            guard.accounting.redacted_attributes_total.saturating_add(u64::from(scrubbed.redacted_count));

        let mut was_dropped_oldest = false;
        while guard.queue.len() >= self.max_spans {
            if guard.queue.pop_front().is_some() {
                guard.accounting.queued_depth = guard.accounting.queued_depth.saturating_sub(1);
            }
            guard.accounting.dropped_queue_full = guard.accounting.dropped_queue_full.saturating_add(1);
            was_dropped_oldest = true;
        }
        guard.queue.push_back(span);
        guard.accounting.enqueued_total = guard.accounting.enqueued_total.saturating_add(1);
        guard.accounting.queued_depth = guard.accounting.queued_depth.saturating_add(1);
        debug_assert!(guard.queue.len() <= self.max_spans);
        debug_assert_eq!(guard.accounting.queued_depth, guard.queue.len() as u64);
        if was_dropped_oldest {
            OtlpEnqueueOutcome::EnqueuedAfterDroppingOldest
        } else {
            OtlpEnqueueOutcome::Enqueued
        }
    }

    /// Drain up to `max_batch` queued spans and deliver them to `sink`.
    ///
    /// If the collector is unreachable, counts the batch under `dropped_collector_unreachable` and
    /// returns immediately without stalling the caller.
    #[must_use]
    pub fn flush_once(&self, sink: &dyn OtlpSinkPort, max_batch: u64) -> OtlpFlushReport {
        let batch_cap = usize::try_from(max_batch).unwrap_or(MAX_OTLP_QUEUE_CAPACITY).clamp(1, MAX_OTLP_QUEUE_CAPACITY);
        let (batch, attempted) = {
            let mut guard = match self.state.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let take_count = guard.queue.len().min(batch_cap);
            let mut drained = Vec::with_capacity(take_count);
            let mut count = 0_u64;
            for _ in 0..take_count {
                if let Some(item) = guard.queue.pop_front() {
                    drained.push(item);
                    count = count.saturating_add(1);
                    guard.accounting.queued_depth = guard.accounting.queued_depth.saturating_sub(1);
                }
            }
            (drained, count)
        };

        if batch.is_empty() {
            return OtlpFlushReport {
                attempted: 0,
                exported: 0,
                dropped_unreachable: 0,
                collector_error: None,
            };
        }

        debug_assert!(!batch.is_empty());
        debug_assert_eq!(attempted, batch.len() as u64);
        match sink.export_batch(&batch) {
            Ok(()) => {
                let mut guard = match self.state.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.accounting.exported_total = guard.accounting.exported_total.saturating_add(attempted);
                OtlpFlushReport {
                    attempted,
                    exported: attempted,
                    dropped_unreachable: 0,
                    collector_error: None,
                }
            }
            Err(error) => {
                let mut guard = match self.state.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.accounting.dropped_collector_unreachable =
                    guard.accounting.dropped_collector_unreachable.saturating_add(attempted);
                OtlpFlushReport {
                    attempted,
                    exported: 0,
                    dropped_unreachable: attempted,
                    collector_error: Some(error),
                }
            }
        }
    }

    /// Snapshot current drop and export accounting counters.
    #[must_use]
    pub fn accounting(&self) -> OtlpDropAccounting {
        match self.state.lock() {
            Ok(guard) => guard.accounting,
            Err(poisoned) => poisoned.into_inner().accounting,
        }
    }
}

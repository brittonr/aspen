use super::*;

pub(super) const PROMETHEUS_MEDIA_TYPE: &str = "text/plain; version=0.0.4";
pub(super) const OTLP_JSON_MEDIA_TYPE: &str = "application/x-ndjson; profile=molten-otlp-v1";
pub(super) const TRACING_MEDIA_TYPE: &str = "application/x-molten-tracing-ref";
const OTLP_EVENT_MEDIA_TYPE: &str = "application/json; profile=molten-otel-event-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellState {
    pub available: bool,
    pub queued_bytes: u64,
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinkCompletion {
    pub completed_tick: u64,
    pub dropped_observations: u64,
    pub failure: Option<AdapterFailureClass>,
}

pub trait ObservationSink {
    fn emit(&mut self, emission: SinkEmission<'_>) -> SinkCompletion;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emission {
    pub media_type: String,
    pub payload: Vec<u8>,
    pub payload_ref: String,
    pub outcome: Artifact<AdapterOutcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Format {
    Prometheus,
    OpenTelemetryJson,
    TracingReference,
}

/// The admitted profile, adapter, delivery request, and shell state that bound one export attempt.
#[derive(Clone, Copy)]
pub struct AdapterDelivery<'a> {
    pub profile: &'a ObservationProfile,
    pub adapter: &'a ObservationAdapterProfile,
    pub request: &'a AdapterDeliveryRequest,
    pub state: &'a ShellState,
    pub last_export_tick: Option<u64>,
}

struct RenderedPayload<'a> {
    media_type: &'a str,
    payload: Vec<u8>,
    payload_ref: String,
}

// r[impl molten.fabric_observability.adapter_contract]
// r[impl molten.fabric_observability.failure_semantics]
pub fn execute_snapshot(
    delivery: AdapterDelivery<'_>,
    snapshot: &ObservationSnapshot,
    format: Format,
    sink: &mut dyn ObservationSink,
) -> crate::failures::Result<Emission> {
    require_class(delivery.adapter.class, format)?;
    let canonical = observation_snapshot(delivery.profile, snapshot, delivery.request.submitted_tick)?;
    let (media_type, payload) = render_snapshot(format, &canonical)?;
    let rendered = RenderedPayload {
        media_type,
        payload,
        payload_ref: canonical.artifact_ref,
    };
    execute_rendered(delivery, rendered, sink)
}

pub fn execute_event(
    delivery: AdapterDelivery<'_>,
    event: &ObservationEvent,
    sink: &mut dyn ObservationSink,
) -> crate::failures::Result<Emission> {
    if !matches!(
        delivery.adapter.class,
        ObservationAdapterClass::Tracing
            | ObservationAdapterClass::OpenTelemetry
            | ObservationAdapterClass::DeterministicSimulation
    ) {
        return Err(crate::failures::Failure::invalid_harness(
            "event export requires tracing, OpenTelemetry, or deterministic simulation adapter",
        ));
    }
    let canonical = observation_event(delivery.profile, event, delivery.request.submitted_tick)?;
    let (media_type, payload) = render_event(delivery.adapter.class, &canonical)?;
    debug_assert!(!canonical.artifact_ref.is_empty());
    debug_assert!(!media_type.is_empty());
    let rendered = RenderedPayload {
        media_type,
        payload,
        payload_ref: canonical.artifact_ref,
    };
    execute_rendered(delivery, rendered, sink)
}

fn execute_rendered(
    delivery: AdapterDelivery<'_>,
    rendered: RenderedPayload<'_>,
    sink: &mut dyn ObservationSink,
) -> crate::failures::Result<Emission> {
    let AdapterDelivery {
        profile,
        adapter,
        request,
        state,
        last_export_tick,
    } = delivery;
    let RenderedPayload {
        media_type,
        payload,
        payload_ref,
    } = rendered;
    validate_request_binding(request, &payload_ref, payload.len())?;
    debug_assert!(!payload_ref.is_empty());
    debug_assert!(!media_type.is_empty());
    let preflight_runtime = AdapterRuntimeObservation {
        available: state.available,
        queued_bytes: state.queued_bytes,
        completed_tick: request.submitted_tick,
        dropped_observations: 0,
        cancelled: state.cancelled,
        failure: None,
    };
    let preflight = evaluate_adapter_delivery(profile, adapter, request, &preflight_runtime, last_export_tick);
    if preflight.kind != AdapterOutcomeKind::Exported {
        return Ok(Emission {
            media_type: media_type.to_string(),
            payload: Vec::new(),
            payload_ref,
            outcome: adapter_outcome(profile, adapter, &preflight)?,
        });
    }
    let completion = sink.emit(SinkEmission {
        media_type,
        payload: &payload,
        payload_ref: &payload_ref,
    });
    let terminal_runtime = AdapterRuntimeObservation {
        available: state.available,
        queued_bytes: state.queued_bytes,
        completed_tick: completion.completed_tick,
        dropped_observations: completion.dropped_observations,
        cancelled: state.cancelled,
        failure: completion.failure,
    };
    let outcome = evaluate_adapter_delivery(profile, adapter, request, &terminal_runtime, last_export_tick);
    let exported_payload = if outcome.kind == AdapterOutcomeKind::Exported {
        payload
    } else {
        Vec::new()
    };
    Ok(Emission {
        media_type: media_type.to_string(),
        payload: exported_payload,
        payload_ref,
        outcome: adapter_outcome(profile, adapter, &outcome)?,
    })
}

fn render_event(
    class: ObservationAdapterClass,
    canonical: &Artifact<ObservationEvent>,
) -> crate::failures::Result<(&'static str, Vec<u8>)> {
    if class == ObservationAdapterClass::Tracing {
        return Ok((TRACING_MEDIA_TYPE, canonical.artifact_ref.as_bytes().to_vec()));
    }
    let attributes = canonical
        .artifact
        .attributes
        .iter()
        .map(|attribute| (attribute.name.clone(), attribute.value.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let payload = serde_json::to_vec(&serde_json::json!({
        "schema": "molten.opentelemetry.event.v1",
        "event_ref": canonical.artifact_ref,
        "kind": canonical.artifact.event_kind,
        "severity": canonical.artifact.severity.as_str(),
        "detail": canonical.artifact.detail,
        "attributes": attributes,
        "observed_tick": canonical.artifact.context.observed_tick,
    }))
    .map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("OpenTelemetry event rendering failed: {error}"))
    })?;
    debug_assert_ne!(class, ObservationAdapterClass::Tracing);
    debug_assert!(!payload.is_empty());
    Ok((OTLP_EVENT_MEDIA_TYPE, payload))
}

pub fn render_prometheus_snapshot(snapshot: &ObservationSnapshot) -> crate::failures::Result<Vec<u8>> {
    let mut output = String::new();
    for series in &snapshot.series {
        output.push_str("# TYPE ");
        output.push_str(&series.metric_name);
        output.push(' ');
        output.push_str(match series.kind {
            MetricKind::Counter => "counter",
            MetricKind::Gauge => "gauge",
        });
        output.push('\n');
        output.push_str(&series.metric_name);
        if !series.identity.labels.is_empty() {
            output.push('{');
            for (index, label) in series.identity.labels.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push_str(&label.name);
                output.push_str("=\"");
                output.push_str(&escape_prometheus_label(&label.value));
                output.push('"');
            }
            output.push('}');
        }
        std::fmt::Write::write_fmt(&mut output, format_args!(" {}\n", series.value)).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("Prometheus metric rendering failed: {error}"))
        })?;
    }
    debug_assert!(snapshot.series.is_empty() || !output.is_empty());
    debug_assert!(output.is_empty() || output.ends_with('\n'));
    Ok(output.into_bytes())
}

pub fn render_opentelemetry_snapshot(snapshot: &ObservationSnapshot) -> crate::failures::Result<Vec<u8>> {
    let mut lines = Vec::with_capacity(snapshot.series.len());
    for series in &snapshot.series {
        let labels = series
            .identity
            .labels
            .iter()
            .map(|label| (label.name.clone(), label.value.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        lines.push(
            serde_json::to_string(&serde_json::json!({
                "schema": "molten.opentelemetry.metric.v1",
                "descriptor_ref": series.identity.descriptor_ref,
                "name": series.metric_name,
                "unit": series.unit,
                "kind": series.kind.as_str(),
                "aggregation": series.aggregation.as_str(),
                "value": series.value,
                "labels": labels,
                "sample_refs": series.source_sample_refs,
                "observed_tick": series.latest_observed_tick,
            }))
            .map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("OpenTelemetry JSON rendering failed: {error}"))
            })?,
        );
    }
    let mut payload = lines.join("\n").into_bytes();
    if !payload.is_empty() {
        payload.push(b'\n');
    }
    debug_assert_eq!(lines.len(), snapshot.series.len());
    debug_assert!(payload.is_empty() || payload.ends_with(b"\n"));
    Ok(payload)
}

pub struct DeterministicSimulationSink {
    pub(super) completion_tick: u64,
    pub(super) max_records: usize,
    pub(super) emitted_refs: Vec<String>,
}

impl DeterministicSimulationSink {
    pub fn new(config: SimulationSinkConfig) -> crate::failures::Result<Self> {
        let max_records =
            crate::bounded::usize_from_u64(config.max_records, "deterministic observation sink record bound")?;
        if max_records == 0 {
            return Err(crate::failures::Failure::invalid_harness(
                "deterministic observation sink record bound must be positive",
            ));
        }
        Ok(Self {
            completion_tick: config.completion_tick,
            max_records,
            emitted_refs: Vec::with_capacity(max_records),
        })
    }

    pub fn emitted_refs(&self) -> &[String] {
        &self.emitted_refs
    }
}

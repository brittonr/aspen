use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinkEmission<'a> {
    pub media_type: &'a str,
    pub payload: &'a [u8],
    pub payload_ref: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationSinkConfig {
    pub completion_tick: u64,
    pub max_records: u64,
}

impl ObservationSink for DeterministicSimulationSink {
    fn emit(&mut self, emission: SinkEmission<'_>) -> SinkCompletion {
        if self.emitted_refs.len() >= self.max_records {
            return SinkCompletion {
                completed_tick: self.completion_tick,
                dropped_observations: 1,
                failure: None,
            };
        }
        self.emitted_refs.push(emission.payload_ref.to_string());
        SinkCompletion {
            completed_tick: self.completion_tick,
            dropped_observations: 0,
            failure: None,
        }
    }
}

pub struct TracingReferenceSink {
    completed_tick: u64,
}

impl TracingReferenceSink {
    pub const fn new(completed_tick: u64) -> Self {
        Self { completed_tick }
    }
}

impl ObservationSink for TracingReferenceSink {
    fn emit(&mut self, emission: SinkEmission<'_>) -> SinkCompletion {
        tracing::info!(
            target: "molten_fabric_observability",
            media_type = emission.media_type,
            canonical_observation_ref = emission.payload_ref,
            "canonical fabric observation exported"
        );
        SinkCompletion {
            completed_tick: self.completed_tick,
            dropped_observations: 0,
            failure: None,
        }
    }
}

pub(super) fn render_snapshot(
    format: Format,
    canonical: &Artifact<ObservationSnapshot>,
) -> crate::failures::Result<(&'static str, Vec<u8>)> {
    match format {
        Format::Prometheus => Ok((PROMETHEUS_MEDIA_TYPE, render_prometheus_snapshot(&canonical.artifact)?)),
        Format::OpenTelemetryJson => Ok((OTLP_JSON_MEDIA_TYPE, render_opentelemetry_snapshot(&canonical.artifact)?)),
        Format::TracingReference => Ok((TRACING_MEDIA_TYPE, canonical.artifact_ref.as_bytes().to_vec())),
    }
}

pub(super) fn require_class(class: ObservationAdapterClass, format: Format) -> crate::failures::Result<()> {
    let is_matches = matches!(
        (class, format),
        (ObservationAdapterClass::Prometheus, Format::Prometheus)
            | (ObservationAdapterClass::OpenTelemetry, Format::OpenTelemetryJson)
            | (ObservationAdapterClass::Tracing, Format::TracingReference)
            | (ObservationAdapterClass::DeterministicSimulation, _)
    );
    if is_matches {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(
            "observation adapter class does not match requested exporter format",
        ))
    }
}

pub(super) fn validate_request_binding(
    request: &AdapterDeliveryRequest,
    expected_payload_ref: &str,
    payload_len: usize,
) -> crate::failures::Result<()> {
    let payload_bytes = u64::try_from(payload_len)
        .map_err(|_| crate::failures::Failure::invalid_harness("export payload length does not fit u64"))?;
    if request.payload_ref != expected_payload_ref || request.payload_bytes != payload_bytes {
        return Err(crate::failures::Failure::invalid_harness(
            "export request does not bind the canonical snapshot ref and rendered byte length",
        ));
    }
    Ok(())
}

pub(super) fn escape_prometheus_label(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            other => escaped.push(other),
        }
    }
    escaped
}

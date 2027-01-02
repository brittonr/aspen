//! Canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope` encode/decode helpers for
//! `molten-fabric-time` profiles, time values, events, runs, and durable schedules.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
// r[impl molten.preserves.mantle_coord_and_rising_tide_envelopes]

mod timers;
mod vocab;

pub use self::timers::*;
pub use self::vocab::*;
use super::*;

/// Encodes an admitted [`Profile`] into a canonical `kamacite-preserves-packed-canonical-v2`
/// `vein_envelope`.
pub fn encode_profile_envelope(
    profile: &Profile,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_PROFILE_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
        &profile.value,
    )
}

/// Strictly decodes a canonical [`Profile`] `vein_envelope`.
pub fn decode_profile_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(
        bytes,
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_PROFILE_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
    )?;
    if envelope.payload.collect_simple_record(FABRIC_TIME_PROFILE_RECORD, None).is_none() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "expected canonical fabric-time profile record inside vein_envelope",
        ));
    }
    Ok(envelope)
}

/// Encodes a canonical [`Value`] into a `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn encode_clock_value_envelope(
    value: &Value,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_VALUE_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
        &value.value,
    )
}

struct NamedEnvelopeSpec<'a> {
    schema: &'a str,
    record_label: &'a str,
    description: &'a str,
}

fn decode_named_envelope(
    bytes: &[u8],
    spec: NamedEnvelopeSpec<'_>,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(
        bytes,
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: spec.schema,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
    )?;
    if envelope.payload.collect_simple_record(spec.record_label, None).is_none() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "expected canonical fabric-time {} record inside vein_envelope",
            spec.description
        )));
    }
    Ok(envelope)
}

/// Strictly decodes a canonical [`Value`] `vein_envelope`.
pub fn decode_clock_value_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    decode_named_envelope(bytes, NamedEnvelopeSpec {
        schema: FABRIC_TIME_VALUE_ENVELOPE_SCHEMA,
        record_label: "fabric-time-value-v1",
        description: "value",
    })
}

/// Encodes a canonical [`Duration`] into a `kamacite-preserves-packed-canonical-v2`
/// `vein_envelope`.
pub fn encode_duration_envelope(
    duration: &Duration,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_DURATION_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
        &duration.value,
    )
}

/// Strictly decodes a canonical [`Duration`] `vein_envelope`.
pub fn decode_duration_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    decode_named_envelope(bytes, NamedEnvelopeSpec {
        schema: FABRIC_TIME_DURATION_ENVELOPE_SCHEMA,
        record_label: "fabric-time-duration-v1",
        description: "duration",
    })
}

/// Encodes a canonical [`Event`] into a `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn encode_event_envelope(
    event: &Event,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_EVENT_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
        &event.value,
    )
}

/// Strictly decodes and structurally validates a canonical [`Event`] `vein_envelope`.
pub fn decode_event_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(
        bytes,
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_EVENT_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
    )?;
    let is_known_event_record = envelope.payload.collect_simple_record(FABRIC_TIME_EVENT_RECORD, None).is_some()
        || envelope.payload.collect_simple_record(FABRIC_SCHEDULER_EVENT_RECORD, None).is_some();
    if !is_known_event_record {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "expected canonical fabric-time event record inside vein_envelope",
        ));
    }
    Ok(envelope)
}

/// Encodes a canonical [`Run`] report into a `kamacite-preserves-packed-canonical-v2`
/// `vein_envelope`.
pub fn encode_run_envelope(
    run: &Run,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_RUN_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
        &run.value,
    )
}

/// Strictly decodes a canonical [`Run`] `vein_envelope` and parses its [`RunReadback`] fail-closed.
pub fn decode_run_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<(RunReadback, molten_preserves_shell::kamacite_v2::IoVeinEnvelope)> {
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(
        bytes,
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: FABRIC_TIME_RUN_ENVELOPE_SCHEMA,
            domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
        },
    )?;
    let readback = parse_run_readback(&envelope.payload)?;
    Ok((readback, envelope))
}

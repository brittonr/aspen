//! Strict canonical decoding of a runtime snapshot.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;

use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::reader::failure::DecodeError;
use molten_preserves_core::reader::failure::DecodeErrorClass;
use molten_preserves_core::view::simple_record_fields;

use super::MAX_SNAPSHOT_ENTRIES;
use super::RuntimeSnapshot;
use crate::error::DataspaceError;
use crate::error::Result;
use crate::turn::RuntimeAssertion;
use crate::turn::RuntimeFacet;
use crate::turn::RuntimeFacetState;
use crate::turn::RuntimeMessage;
use crate::turn::RuntimeObserver;
use crate::value::RuntimeValue;

/// Strict canonical decode, keeping the shell's failure classes: bytes no Preserves reader accepts
/// are `Preserves` failures; parseable bytes that are not the canonical encoding of their value,
/// or exceed a limit, are denials.
pub fn strict_canonical_decode(bytes: &[u8]) -> Result<PackedValue> {
    decode_canonical(bytes, &DecodeLimits::IN_MEMORY).map_err(strict_decode_failure)
}

fn strict_decode_failure(error: DecodeError) -> DataspaceError {
    match error.class() {
        DecodeErrorClass::Malformed => DataspaceError::Malformed(format!("malformed packed Preserves input: {error}")),
        DecodeErrorClass::NonCanonical => DataspaceError::Canonical(format!(
            "strict canonical Preserves decode failed: input bytes differ from canonical re-encoding: {error}"
        )),
        DecodeErrorClass::Limit => {
            DataspaceError::Canonical(format!("strict canonical Preserves decode failed: {error}"))
        }
    }
}

fn snapshot_error(message: String) -> DataspaceError {
    DataspaceError::Snapshot(message)
}

impl RuntimeSnapshot {
    pub fn from_canonical_bytes(bytes: &[u8]) -> Result<Self> {
        let decoded = strict_canonical_decode(bytes)?;
        let fields = simple_record_fields(&decoded, "runtime-snapshot-v1", 7)?;
        let mut snapshot = Self {
            logical_time: number(&fields[0])?,
            rng_state: number(&fields[1])?,
            effect_sequence: number(&fields[2])?,
            messages: BTreeSet::new(),
            assertions: BTreeSet::new(),
            observers: BTreeSet::new(),
            facets: BTreeMap::new(),
        };
        for value in sequence_values(&fields[3])? {
            snapshot.messages.insert(message(value)?);
        }
        for value in sequence_values(&fields[4])? {
            snapshot.assertions.insert(assertion(value)?);
        }
        for value in sequence_values(&fields[5])? {
            snapshot.observers.insert(observer(value)?);
        }
        for value in sequence_values(&fields[6])? {
            let facet = facet(value)?;
            if snapshot.facets.insert(facet.facet_id.clone(), facet).is_some() {
                return Err(snapshot_error("duplicate runtime snapshot facet".into()));
            }
        }
        // Re-encoding checks value references, order, duplicate set members and every closed
        // record field, not just Preserves wire canonicality.
        if snapshot.canonical_bytes() != bytes {
            return Err(snapshot_error("runtime snapshot is not normalized or has crossed value refs".into()));
        }
        snapshot.validate_for_restore()?;
        Ok(snapshot)
    }
}

fn message(value: &PackedValue) -> Result<RuntimeMessage> {
    let fields = simple_record_fields(value, "runtime-message-v1", 4)?;
    Ok(RuntimeMessage {
        from: text(&fields[0])?,
        to: text(&fields[1])?,
        body: RuntimeValue::new(fields[2].clone()),
    })
}

fn assertion(value: &PackedValue) -> Result<RuntimeAssertion> {
    let fields = simple_record_fields(value, "runtime-assertion-v1", 4)?;
    Ok(RuntimeAssertion {
        actor: text(&fields[0])?,
        value: RuntimeValue::new(fields[1].clone()),
        facet: optional_text(&fields[3])?,
    })
}

fn observer(value: &PackedValue) -> Result<RuntimeObserver> {
    let fields = simple_record_fields(value, "runtime-observer-v1", 4)?;
    Ok(RuntimeObserver {
        actor: text(&fields[0])?,
        pattern: RuntimeValue::new(fields[1].clone()),
        facet: optional_text(&fields[3])?,
    })
}

fn facet(value: &PackedValue) -> Result<RuntimeFacet> {
    let fields = simple_record_fields(value, "runtime-facet-v1", 5)?;
    let facet_id = text(&fields[0])?;
    let actor = text(&fields[1])?;
    let parent = optional_text(&fields[2])?;
    let state = match text(&fields[3])?.as_str() {
        "running" => RuntimeFacetState::Running,
        "stopped" => RuntimeFacetState::Stopped,
        _ => return Err(snapshot_error("unknown runtime facet state".into())),
    };
    Ok(RuntimeFacet {
        facet_id,
        actor,
        parent,
        state,
        stop_handler_ref: optional_text(&fields[4])?,
    })
}

fn sequence_values(value: &PackedValue) -> Result<&[PackedValue]> {
    let PackedValue::Sequence(values) = value else {
        return Err(snapshot_error("expected runtime snapshot sequence".into()));
    };
    if values.len() > MAX_SNAPSHOT_ENTRIES {
        return Err(snapshot_error("runtime snapshot sequence exceeds bound".into()));
    }
    Ok(values)
}

fn text(value: &PackedValue) -> Result<String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| snapshot_error("expected runtime snapshot text".into()))
}

fn optional_text(value: &PackedValue) -> Result<Option<String>> {
    let value = text(value)?;
    Ok((!value.is_empty()).then_some(value))
}

fn number(value: &PackedValue) -> Result<u64> {
    crate::packed::as_u64(value)
        .ok_or_else(|| snapshot_error("expected runtime snapshot u64".into()))?
        .map_err(|error| snapshot_error(format!("runtime snapshot integer: {error}")))
}

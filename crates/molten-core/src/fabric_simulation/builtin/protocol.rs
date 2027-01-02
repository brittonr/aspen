// The reference extension's protocol projections.
//
// The reference services own their projection meaning: each state projects to
// a canonical Preserves value with explicit field order and sorted keys, never
// to Rust debug text. A separate decoder reads projected values back for the
// independent oracle, so the oracle never inspects the transition's own state.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The protocol name every reference projection carries.
pub const REFERENCE_PROTOCOL: &str = "molten.reference-services";

/// The canonical projection of a reference service state.
// r[impl molten.fabric_simulation.protocol_projection]
pub fn reference_state_value(state: &ReferenceServiceState) -> crate::protocol_oracle::CanonicalValue {
    match state {
        ReferenceServiceState::TransactionalKeyValue(state) => {
            crate::protocol_oracle::CanonicalValue::record("transactional-key-value", vec![
                crate::protocol_oracle::CanonicalValue::unsigned(state.version),
                crate::protocol_oracle::CanonicalValue::Sequence(
                    state
                        .values
                        .iter()
                        .map(|(key, value)| {
                            crate::protocol_oracle::CanonicalValue::record("entry", vec![
                                crate::protocol_oracle::CanonicalValue::string(key),
                                crate::protocol_oracle::CanonicalValue::string(value),
                            ])
                        })
                        .collect(),
                ),
                crate::protocol_oracle::CanonicalValue::optional(
                    state.recovered_version.map(crate::protocol_oracle::CanonicalValue::unsigned),
                ),
            ])
        }
        ReferenceServiceState::ReplicatedLog(state) => {
            crate::protocol_oracle::CanonicalValue::record("replicated-log", vec![
                crate::protocol_oracle::CanonicalValue::unsigned(state.next_sequence),
                crate::protocol_oracle::CanonicalValue::unsigned(state.retained_from),
                crate::protocol_oracle::CanonicalValue::optional(
                    state.replicated_through.map(crate::protocol_oracle::CanonicalValue::unsigned),
                ),
                crate::protocol_oracle::CanonicalValue::Sequence(
                    state
                        .entries
                        .iter()
                        .map(|entry| {
                            crate::protocol_oracle::CanonicalValue::record("entry", vec![
                                crate::protocol_oracle::CanonicalValue::unsigned(entry.sequence),
                                crate::protocol_oracle::CanonicalValue::string(&entry.payload_ref),
                            ])
                        })
                        .collect(),
                ),
            ])
        }
        ReferenceServiceState::DistributedScheduler(state) => {
            crate::protocol_oracle::CanonicalValue::record("distributed-scheduler", vec![
                crate::protocol_oracle::CanonicalValue::Sequence(
                    state
                        .jobs
                        .iter()
                        .map(|(job_id, job)| {
                            crate::protocol_oracle::CanonicalValue::record("job", vec![
                                crate::protocol_oracle::CanonicalValue::string(job_id),
                                crate::protocol_oracle::CanonicalValue::symbol(job.phase.as_str()),
                                crate::protocol_oracle::CanonicalValue::optional(
                                    job.lease_owner.as_deref().map(crate::protocol_oracle::CanonicalValue::string),
                                ),
                                crate::protocol_oracle::CanonicalValue::unsigned(job.lease_epoch),
                                crate::protocol_oracle::CanonicalValue::optional(
                                    job.authoritative_completion_ref
                                        .as_deref()
                                        .map(crate::protocol_oracle::CanonicalValue::string),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ])
        }
    }
}

/// The canonical identity of a reference state.
pub fn reference_state_ref(state: &ReferenceServiceState) -> String {
    crate::protocol_oracle::state_ref_of(&reference_state_value(state))
}

/// The logical position of a reference state: the transaction version, the
/// next log offset, or the scheduler's applied transition count.
pub const fn reference_logical_position(state: &ReferenceServiceState, applied_transitions: u64) -> u64 {
    match state {
        ReferenceServiceState::TransactionalKeyValue(state) => state.version,
        ReferenceServiceState::ReplicatedLog(state) => state.next_sequence,
        ReferenceServiceState::DistributedScheduler(_) => applied_transitions,
    }
}

/// Decode a projected value back into a reference state, or `None` when the
/// value is not a well-formed reference projection.
pub fn decode_reference_state(value: &crate::protocol_oracle::CanonicalValue) -> Option<ReferenceServiceState> {
    let crate::protocol_oracle::CanonicalValue::Record { label, fields } = value else {
        return None;
    };
    let decoded = match (label.as_str(), fields.as_slice()) {
        ("transactional-key-value", [version, values, recovered]) => {
            let decoded = sequence(values)?
                .iter()
                .map(|entry| {
                    let [key, value] = record(entry, "entry")? else {
                        return None;
                    };
                    Some((string(key)?, string(value)?))
                })
                .collect::<Option<alloc::collections::BTreeMap<_, _>>>()?;
            Some(ReferenceServiceState::TransactionalKeyValue(TransactionalKeyValueState {
                version: unsigned(version)?,
                values: decoded,
                recovered_version: optional(recovered, unsigned)?,
            }))
        }
        ("replicated-log", [next_sequence, retained_from, replicated, entries]) => {
            let mut decoded = Vec::with_capacity(sequence(entries)?.len());
            for entry in sequence(entries)? {
                let [seq, payload_ref] = record(entry, "entry")? else {
                    return None;
                };
                decoded.push(ReplicatedLogEntry {
                    sequence: unsigned(seq)?,
                    payload_ref: string(payload_ref)?,
                });
            }
            Some(ReferenceServiceState::ReplicatedLog(ReplicatedLogState {
                next_sequence: unsigned(next_sequence)?,
                retained_from: unsigned(retained_from)?,
                replicated_through: optional(replicated, unsigned)?,
                entries: decoded,
            }))
        }
        ("distributed-scheduler", [jobs]) => {
            let decoded = sequence(jobs)?
                .iter()
                .map(|job| {
                    let [job_id, phase, owner, epoch, completion] = record(job, "job")? else {
                        return None;
                    };
                    Some((string(job_id)?, ReferenceJobState {
                        phase: phase_of(phase)?,
                        lease_owner: optional(owner, string)?,
                        lease_epoch: unsigned(epoch)?,
                        authoritative_completion_ref: optional(completion, string)?,
                    }))
                })
                .collect::<Option<alloc::collections::BTreeMap<_, _>>>()?;
            Some(ReferenceServiceState::DistributedScheduler(DistributedSchedulerState { jobs: decoded }))
        }
        _ => None,
    }?;
    debug_assert!(!label.is_empty());
    debug_assert!(!fields.is_empty());
    Some(decoded)
}

fn record<'a>(
    value: &'a crate::protocol_oracle::CanonicalValue,
    expected: &str,
) -> Option<&'a [crate::protocol_oracle::CanonicalValue]> {
    match value {
        crate::protocol_oracle::CanonicalValue::Record { label, fields } if label == expected => Some(fields),
        crate::protocol_oracle::CanonicalValue::Integer(_)
        | crate::protocol_oracle::CanonicalValue::String(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Symbol(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. }
        | crate::protocol_oracle::CanonicalValue::Sequence(_) => None,
    }
}

fn sequence(value: &crate::protocol_oracle::CanonicalValue) -> Option<&[crate::protocol_oracle::CanonicalValue]> {
    match value {
        crate::protocol_oracle::CanonicalValue::Sequence(items) => Some(items),
        crate::protocol_oracle::CanonicalValue::Integer(_)
        | crate::protocol_oracle::CanonicalValue::String(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Symbol(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. } => None,
    }
}

fn unsigned(value: &crate::protocol_oracle::CanonicalValue) -> Option<u64> {
    match value {
        crate::protocol_oracle::CanonicalValue::Integer(integer) => u64::try_from(*integer).ok(),
        crate::protocol_oracle::CanonicalValue::String(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Symbol(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. }
        | crate::protocol_oracle::CanonicalValue::Sequence(_) => None,
    }
}

fn string(value: &crate::protocol_oracle::CanonicalValue) -> Option<String> {
    match value {
        crate::protocol_oracle::CanonicalValue::String(text) => Some(text.clone()),
        crate::protocol_oracle::CanonicalValue::Integer(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Symbol(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. }
        | crate::protocol_oracle::CanonicalValue::Sequence(_) => None,
    }
}

fn optional<T>(
    value: &crate::protocol_oracle::CanonicalValue,
    decode: fn(&crate::protocol_oracle::CanonicalValue) -> Option<T>,
) -> Option<Option<T>> {
    match value {
        crate::protocol_oracle::CanonicalValue::Record { label, fields } if label == "none" && fields.is_empty() => {
            Some(None)
        }
        crate::protocol_oracle::CanonicalValue::Record { label, fields } if label == "some" => {
            match fields.as_slice() {
                [inner] => decode(inner).map(Some),
                _ => None,
            }
        }
        crate::protocol_oracle::CanonicalValue::Integer(_)
        | crate::protocol_oracle::CanonicalValue::String(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Symbol(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. }
        | crate::protocol_oracle::CanonicalValue::Sequence(_) => None,
    }
}

fn phase_of(value: &crate::protocol_oracle::CanonicalValue) -> Option<ReferenceJobPhase> {
    match value {
        crate::protocol_oracle::CanonicalValue::Symbol(name) => match name.as_str() {
            "pending" => Some(ReferenceJobPhase::Pending),
            "leased" => Some(ReferenceJobPhase::Leased),
            "completed" => Some(ReferenceJobPhase::Completed),
            _ => None,
        },
        crate::protocol_oracle::CanonicalValue::Integer(_)
        | crate::protocol_oracle::CanonicalValue::String(_)
        | crate::protocol_oracle::CanonicalValue::Bytes(_)
        | crate::protocol_oracle::CanonicalValue::Record { .. }
        | crate::protocol_oracle::CanonicalValue::Sequence(_) => None,
    }
}

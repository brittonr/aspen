//! Canonical Preserves values of fast-path operations, commands, and acceptance records, shared by
//! the wire, the durable acceptance table, and request refs. Decoding is strict: exact labels,
//! exact arities, and bounded sequences.

use preserves::ValueImpl;

type Value = preserves::Value<preserves::IOValue>;
type Operation = molten_fastpath_core::quorate::OperationIdentity;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;
type Shape = molten_fastpath_core::commute::CommandShape;
type Record = molten_fastpath_core::acceleration::accept::AcceptanceRecord;
type Decision = molten_fastpath_core::acceleration::accept::AcknowledgementDecision;
type Withhold = molten_fastpath_core::acceleration::accept::WithholdCause;
type Cause = molten_fastpath_core::acceleration::charter::FallbackCause;
/// A one-field command shape label and its constructor.
type SingleShape = (&'static str, fn(String) -> Shape);
/// A two-field command shape label and its constructor.
type PairShape = (&'static str, fn((String, String)) -> Shape);

/// The most operations one view-local sequence (a prefix, a report, an install) may carry.
pub const MAX_FAST_PATH_VIEW_OPERATIONS: usize = 1_024;

const OPERATION_ARITY: usize = 10;
const COMMAND_ARITY: usize = 4;
const RECORD_ARITY: usize = 7;
const PAIR_ARITY: usize = 2;
const SINGLE_ARITY: usize = 1;

fn text(value: &str) -> preserves::IOValue {
    crate::codec::string(value)
}

pub(in super::super) fn fields(value: &Value, label: &str, arity: usize) -> crate::failures::Result<Vec<Value>> {
    let fields = value.collect_simple_record(label, Some(arity)).ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!("expected canonical fast-path {label} record"))
    })?;
    Ok(fields.iter().collect())
}

pub(in super::super) fn string_of(value: &Value, what: &str) -> crate::failures::Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected string for fast-path {what}")))
}

pub(in super::super) fn count_of(value: &Value, what: &str) -> crate::failures::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected u64 for fast-path {what}")))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("fast-path {what} out of range: {error}")))
}

pub(in super::super) fn position_of(value: &Value, what: &str) -> crate::failures::Result<usize> {
    usize::try_from(count_of(value, what)?)
        .map_err(|_| crate::failures::Failure::invalid_harness(format!("fast-path {what} exceeds the index range")))
}

pub(in super::super) fn position_value(position: usize) -> crate::failures::Result<preserves::IOValue> {
    u64::try_from(position)
        .map(crate::codec::u64_value)
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path position exceeds u64"))
}

/// The bounded items of a canonical sequence.
pub(in super::super) fn items_of(value: &Value, what: &str) -> crate::failures::Result<Vec<Value>> {
    let sequence = value
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected sequence for fast-path {what}")))?;
    let items: Vec<Value> = sequence.as_ref().as_slice().to_vec();
    if items.len() > MAX_FAST_PATH_VIEW_OPERATIONS {
        return Err(crate::failures::Failure::invalid_harness(format!("fast-path {what} exceeds its bound")));
    }
    Ok(items)
}

pub(in super::super) fn operation_value(operation: &Operation) -> preserves::IOValue {
    crate::codec::record("fastpath-operation-v1", vec![
        text(&operation.command_ref),
        text(&operation.session_ref),
        crate::codec::u64_value(operation.session_sequence),
        text(&operation.group_ref),
        crate::codec::u64_value(operation.extension_generation),
        text(&operation.application_schema_ref),
        text(&operation.policy_ref),
        text(&operation.authority_ref),
        text(&operation.resource_ref),
        crate::codec::u64_value(operation.engine_epoch),
    ])
}

pub(in super::super) fn operation_of(value: &Value) -> crate::failures::Result<Operation> {
    let fields = fields(value, "fastpath-operation-v1", OPERATION_ARITY)?;
    Ok(Operation {
        command_ref: string_of(&fields[0], "command ref")?,
        session_ref: string_of(&fields[1], "session ref")?,
        session_sequence: count_of(&fields[2], "session sequence")?,
        group_ref: string_of(&fields[3], "group ref")?,
        extension_generation: count_of(&fields[4], "extension generation")?,
        application_schema_ref: string_of(&fields[5], "application schema ref")?,
        policy_ref: string_of(&fields[6], "policy ref")?,
        authority_ref: string_of(&fields[7], "authority ref")?,
        resource_ref: string_of(&fields[8], "resource ref")?,
        engine_epoch: count_of(&fields[9], "engine epoch")?,
    })
}

pub(in super::super) fn operations_value(operations: &[Operation]) -> preserves::IOValue {
    crate::codec::sequence(operations.iter().map(operation_value).collect())
}

pub(in super::super) fn operations_of(value: &Value, what: &str) -> crate::failures::Result<Vec<Operation>> {
    items_of(value, what)?.as_slice().iter().map(operation_of).collect()
}

/// The base-engine request ref of an operation: one canonical identity on both paths.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub fn request_ref(operation: &Operation) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("fastpath-operation-request-v1", vec![operation_value(
        operation,
    )]))
}

fn shape_value(shape: &Shape) -> preserves::IOValue {
    let (label, values): (&'static str, Vec<&str>) = match shape {
        Shape::Get { key } => ("get", vec![key.as_str()]),
        Shape::Put { key, value_ref } => ("put", vec![key.as_str(), value_ref.as_str()]),
        Shape::Delete { key } => ("delete", vec![key.as_str()]),
        Shape::Range { start, end } => ("range", vec![start.as_str(), end.as_str()]),
        Shape::Alias { alias } => ("alias", vec![alias.as_str()]),
        Shape::Conditional { key, precondition_ref } => ("conditional", vec![key.as_str(), precondition_ref.as_str()]),
        Shape::ResponseDependent { key, dependency_ref } => {
            ("response-dependent", vec![key.as_str(), dependency_ref.as_str()])
        }
        Shape::Unknown { schema_ref } => ("unknown", vec![schema_ref.as_str()]),
    };
    crate::codec::record(label, values.into_iter().map(text).collect())
}

fn single(value: &Value, label: &str) -> Option<crate::failures::Result<String>> {
    let fields = value.collect_simple_record(label, Some(SINGLE_ARITY))?;
    let fields: Vec<Value> = fields.iter().collect();
    Some(string_of(&fields[0], label))
}

fn pair(value: &Value, label: &str) -> Option<crate::failures::Result<(String, String)>> {
    let fields = value.collect_simple_record(label, Some(PAIR_ARITY))?;
    let fields: Vec<Value> = fields.iter().collect();
    Some(string_of(&fields[0], label).and_then(|first| Ok((first, string_of(&fields[1], label)?))))
}

fn shape_of(value: &Value) -> crate::failures::Result<Shape> {
    let singles: [SingleShape; 4] = [
        ("get", |key| Shape::Get { key }),
        ("delete", |key| Shape::Delete { key }),
        ("alias", |alias| Shape::Alias { alias }),
        ("unknown", |schema_ref| Shape::Unknown { schema_ref }),
    ];
    for (label, build) in singles {
        if let Some(decoded) = single(value, label) {
            return decoded.map(build);
        }
    }
    let pairs: [PairShape; 4] = [
        ("put", |(key, value_ref)| Shape::Put { key, value_ref }),
        ("range", |(start, end)| Shape::Range { start, end }),
        ("conditional", |(key, precondition_ref)| Shape::Conditional { key, precondition_ref }),
        ("response-dependent", |(key, dependency_ref)| Shape::ResponseDependent { key, dependency_ref }),
    ];
    for (label, build) in pairs {
        if let Some(decoded) = pair(value, label) {
            return decoded.map(build);
        }
    }
    Err(crate::failures::Failure::invalid_harness("unsupported canonical fast-path command shape"))
}

pub(in super::super) fn command_value(command: &Command) -> preserves::IOValue {
    crate::codec::record("fastpath-command-v1", vec![
        text(&command.command_ref),
        text(&command.application_schema_ref),
        text(&command.command_schema_ref),
        shape_value(&command.shape),
    ])
}

pub(in super::super) fn command_of(value: &Value) -> crate::failures::Result<Command> {
    let fields = fields(value, "fastpath-command-v1", COMMAND_ARITY)?;
    Ok(Command {
        command_ref: string_of(&fields[0], "command ref")?,
        application_schema_ref: string_of(&fields[1], "application schema ref")?,
        command_schema_ref: string_of(&fields[2], "command schema ref")?,
        shape: shape_of(&fields[3])?,
    })
}

const DECISIONS: [(&str, Decision); 6] = [
    ("acknowledge", Decision::Acknowledge),
    ("withhold-conflict", Decision::Withhold(Withhold::Conflict)),
    ("withhold-invalid-contract", Decision::Withhold(Withhold::Fallback(Cause::InvalidContract))),
    ("withhold-schema-drift", Decision::Withhold(Withhold::Fallback(Cause::SchemaDrift))),
    ("withhold-unresolved-shape", Decision::Withhold(Withhold::Fallback(Cause::UnresolvedShape))),
    ("withhold-inflight-bound", Decision::Withhold(Withhold::Fallback(Cause::InflightBoundExceeded))),
];

fn decision_value(decision: Decision) -> preserves::IOValue {
    let label = DECISIONS.iter().find(|(_, known)| *known == decision).map_or("acknowledge", |(label, _)| label);
    crate::codec::record(label, Vec::new())
}

fn decision_of(value: &Value) -> crate::failures::Result<Decision> {
    DECISIONS
        .iter()
        .find(|(label, _)| value.collect_simple_record(label, Some(0)).is_some())
        .map(|(_, decision)| *decision)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("unsupported canonical fast-path decision"))
}

/// The canonical bytes of an acceptance record, as the durable table stores them.
pub fn record_bytes(record: &Record) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("fastpath-acceptance-record-v1", vec![
        text(&record.replica_id),
        crate::codec::u64_value(record.acceleration_view),
        crate::codec::u64_value(record.base_view),
        position_value(record.position)?,
        operation_value(&record.operation),
        command_value(&record.command),
        decision_value(record.decision),
    ]))
}

/// Decode durable acceptance record bytes strictly.
pub fn record_of(bytes: &[u8]) -> crate::failures::Result<Record> {
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = fields(&decoded.value, "fastpath-acceptance-record-v1", RECORD_ARITY)?;
    Ok(Record {
        replica_id: string_of(&fields[0], "record replica")?,
        acceleration_view: count_of(&fields[1], "record acceleration view")?,
        base_view: count_of(&fields[2], "record base view")?,
        position: position_of(&fields[3], "record position")?,
        operation: operation_of(&fields[4])?,
        command: command_of(&fields[5])?,
        decision: decision_of(&fields[6])?,
    })
}

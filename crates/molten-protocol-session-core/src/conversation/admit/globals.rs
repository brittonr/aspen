//! A protocol's global behavior as a canonical value: a linear script or one choice.

use super::super::wire::*;

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolCommInput = crate::manifest::ProtocolCommInput;
type ProtocolGlobal = crate::manifest::ProtocolGlobal;

const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

pub fn protocol_comm_value(input: &ProtocolCommInput) -> Result<Value> {
    crate::rules::validate_name(&input.from_role, "protocol comm from role")?;
    crate::rules::validate_name(&input.to_role, "protocol comm to role")?;
    crate::rules::validate_name(&input.label, "protocol comm label")?;
    crate::rules::validate_name(&input.payload_tag, "protocol comm payload tag")?;
    Ok(record("comm", vec![
        record("from", vec![string(&input.from_role)]),
        record("to", vec![string(&input.to_role)]),
        record("label", vec![string(&input.label)]),
        record("payload", vec![string(&input.payload_tag)]),
    ]))
}

pub fn protocol_global_script_value(steps: &[ProtocolCommInput]) -> Result<Value> {
    crate::rules::ensure_count_at_most(steps.len(), MAX_PROTOCOL_STEPS, "protocol script steps")?;
    let mut values = Vec::with_capacity(steps.len());
    for step in steps {
        values.push(protocol_comm_value(step)?);
    }
    Ok(record("global-script", vec![sequence(values)]))
}

pub fn protocol_global_choice_value(input: &crate::manifest::ProtocolChoiceInput) -> Result<Value> {
    crate::rules::validate_name(&input.decider, "protocol choice decider")?;
    crate::rules::ensure_count_at_most(input.branches.len(), MAX_PROTOCOL_ITEMS, "protocol choice branches")?;
    let mut branches = Vec::with_capacity(input.branches.len());
    for branch in &input.branches {
        crate::rules::validate_name(&branch.label, "protocol branch label")?;
        crate::rules::ensure_count_at_most(branch.steps.len(), MAX_PROTOCOL_STEPS, "protocol branch steps")?;
        let mut steps = Vec::with_capacity(branch.steps.len());
        for step in &branch.steps {
            steps.push(protocol_comm_value(step)?);
        }
        branches.push(record("branch", vec![string(&branch.label), sequence(steps)]));
    }
    Ok(record("global-choice", vec![
        record("decider", vec![string(&input.decider)]),
        record("branches", vec![sequence(branches)]),
    ]))
}

pub(crate) fn parse_protocol_global(value: &Value) -> Result<ProtocolGlobal> {
    if is_record(value, "global-script", 1) {
        return Ok(ProtocolGlobal::Script(parse_step_sequence(value, "global-script")?));
    }
    let fields = simple_record(value, "global-choice", 2, "expected protocol global script or choice")?;
    let decider = record_string(&fields[0], "decider")?;
    let branch_fields = simple_record(&fields[1], "branches", 1, "expected protocol choice branches")?;
    let branch_values = as_sequence(&branch_fields[0])
        .ok_or_else(|| ProtocolError::artifact("expected protocol choice branch sequence"))?;
    crate::rules::ensure_count_at_most(branch_values.len(), MAX_PROTOCOL_ITEMS, "protocol choice branches")?;
    let mut branches = Vec::with_capacity(branch_values.len());
    for branch in branch_values {
        let branch_fields = simple_record(branch, "branch", 2, "expected protocol branch")?;
        let label = required_string(&branch_fields[0], "protocol branch label")?;
        let steps = parse_comm_sequence_value(&branch_fields[1], "protocol branch steps")?;
        branches.push(crate::manifest::ProtocolBranchInput { label, steps });
    }
    Ok(ProtocolGlobal::Choice(crate::manifest::ProtocolChoiceInput { decider, branches }))
}

fn parse_step_sequence(value: &Value, label: &str) -> Result<Vec<ProtocolCommInput>> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} [...]>"))?;
    parse_comm_sequence_value(&fields[0], label)
}

fn parse_comm_sequence_value(value: &Value, label: &str) -> Result<Vec<ProtocolCommInput>> {
    let steps = as_sequence(value)
        .ok_or_else(|| ProtocolError::artifact(format!("expected protocol comm sequence for {label}")))?;
    crate::rules::ensure_count_at_most(steps.len(), MAX_PROTOCOL_STEPS, label)?;
    let mut parsed = Vec::with_capacity(steps.len());
    for step in steps {
        parsed.push(parse_comm_step(step)?);
    }
    Ok(parsed)
}

fn parse_comm_step(value: &Value) -> Result<ProtocolCommInput> {
    let fields = simple_record(value, "comm", 4, "expected protocol comm step")?;
    Ok(ProtocolCommInput {
        from_role: record_string(&fields[0], "from")?,
        to_role: record_string(&fields[1], "to")?,
        label: record_string(&fields[2], "label")?,
        payload_tag: record_string(&fields[3], "payload")?,
    })
}

/// The decimal text of an integer wider than 128 bits, by long division of its magnitude.
pub(super) fn wide_decimal(integer: &molten_preserves_core::model::signed::PackedInteger) -> String {
    let bytes = integer.as_be_bytes();
    let is_negative = integer.is_negative();
    let mut magnitude = if is_negative { negated(bytes) } else { bytes.to_vec() };
    let mut digits = Vec::with_capacity(bytes.len().saturating_mul(3));
    for _digit in 0..bytes.len().saturating_mul(3).saturating_add(1) {
        if magnitude.iter().all(|byte| *byte == 0) {
            break;
        }
        let mut remainder = 0u16;
        for byte in &mut magnitude {
            // `remainder < 10`, so `current < 2560` and `current / 10 < 256`: the low byte is exact.
            let current = (remainder << 8) | u16::from(*byte);
            *byte = (current / 10).to_le_bytes()[0];
            remainder = current % 10;
        }
        digits.push(char::from(b'0' + remainder.to_le_bytes()[0]));
    }
    if is_negative {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// The two's-complement negation of big-endian `bytes`.
fn negated(bytes: &[u8]) -> Vec<u8> {
    let mut negated = bytes.iter().map(|byte| !byte).collect::<Vec<_>>();
    for byte in negated.iter_mut().rev() {
        let (sum, carry) = byte.overflowing_add(1);
        *byte = sum;
        if !carry {
            break;
        }
    }
    negated
}

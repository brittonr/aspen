//! A protocol's global behavior as a canonical value: a linear script or one choice.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type CommInput = crate::manifest::CommInput;
type GlobalScript = crate::manifest::GlobalScript;

const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

pub fn comm_step_value(input: &CommInput) -> Result<Value> {
    crate::rules::validate_name(&input.from_role, molten_preserves_core::view::FieldLabel("protocol comm from role"))?;
    crate::rules::validate_name(&input.to_role, molten_preserves_core::view::FieldLabel("protocol comm to role"))?;
    crate::rules::validate_name(&input.label, molten_preserves_core::view::FieldLabel("protocol comm label"))?;
    crate::rules::validate_name(
        &input.payload_tag,
        molten_preserves_core::view::FieldLabel("protocol comm payload tag"),
    )?;
    Ok(record("comm", vec![
        record("from", vec![string(&input.from_role)]),
        record("to", vec![string(&input.to_role)]),
        record("label", vec![string(&input.label)]),
        record("payload", vec![string(&input.payload_tag)]),
    ]))
}

pub fn choreography_script_value(steps: &[CommInput]) -> Result<Value> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: steps.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol script steps",
    )?;
    let mut values = Vec::with_capacity(steps.len());
    for step in steps {
        values.push(comm_step_value(step)?);
    }
    Ok(record("global-script", vec![sequence(values)]))
}

fn branch_arm_value(branch: &crate::manifest::BranchInput) -> Result<Value> {
    crate::rules::validate_name(&branch.label, molten_preserves_core::view::FieldLabel("protocol branch label"))?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: branch.steps.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol branch steps",
    )?;
    let steps = branch.steps.iter().map(comm_step_value).collect::<Result<Vec<_>>>()?;
    Ok(record("branch", vec![string(&branch.label), sequence(steps)]))
}

pub fn choreography_choice_value(input: &crate::manifest::ChoiceInput) -> Result<Value> {
    crate::rules::validate_name(&input.decider, molten_preserves_core::view::FieldLabel("protocol choice decider"))?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.branches.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol choice branches",
    )?;
    let branches = input.branches.iter().map(branch_arm_value).collect::<Result<Vec<_>>>()?;
    Ok(record("global-choice", vec![
        record("decider", vec![string(&input.decider)]),
        record("branches", vec![sequence(branches)]),
    ]))
}

pub(crate) fn parse_choreography_script(value: &Value) -> Result<GlobalScript> {
    if is_record(value, "global-script", 1) {
        return Ok(GlobalScript::Script(parse_step_sequence(value, "global-script")?));
    }
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("global-choice"),
        2,
        "expected protocol global script or choice",
    )?;
    let decider = record_string(&fields[0], "decider")?;
    let branch_fields = simple_record(
        &fields[1],
        molten_preserves_core::view::FieldLabel("branches"),
        1,
        "expected protocol choice branches",
    )?;
    let branch_values = as_sequence(&branch_fields[0])
        .ok_or_else(|| KernelError::artifact("expected protocol choice branch sequence"))?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: branch_values.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol choice branches",
    )?;
    let mut branches = Vec::with_capacity(branch_values.len());
    for branch in branch_values {
        let branch_fields =
            simple_record(branch, molten_preserves_core::view::FieldLabel("branch"), 2, "expected protocol branch")?;
        let label = required_string(&branch_fields[0], "protocol branch label")?;
        let steps = parse_comm_sequence_value(&branch_fields[1], "protocol branch steps")?;
        branches.push(crate::manifest::BranchInput { label, steps });
    }
    debug_assert_eq!(branches.len(), branch_values.len());
    debug_assert!(branches.len() <= MAX_PROTOCOL_ITEMS);
    Ok(GlobalScript::Choice(crate::manifest::ChoiceInput { decider, branches }))
}

fn parse_step_sequence(value: &Value, label: &str) -> Result<Vec<CommInput>> {
    let fields =
        simple_record(value, molten_preserves_core::view::FieldLabel(label), 1, &format!("expected <{label} [...]>"))?;
    parse_comm_sequence_value(&fields[0], label)
}

fn parse_comm_sequence_value(value: &Value, label: &str) -> Result<Vec<CommInput>> {
    let steps = as_sequence(value)
        .ok_or_else(|| KernelError::artifact(format!("expected protocol comm sequence for {label}")))?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: steps.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        label,
    )?;
    let mut parsed = Vec::with_capacity(steps.len());
    for step in steps {
        parsed.push(parse_comm_step(step)?);
    }
    Ok(parsed)
}

fn parse_comm_step(value: &Value) -> Result<CommInput> {
    let fields =
        simple_record(value, molten_preserves_core::view::FieldLabel("comm"), 4, "expected protocol comm step")?;
    Ok(CommInput {
        from_role: record_string(&fields[0], "from")?,
        to_role: record_string(&fields[1], "to")?,
        label: record_string(&fields[2], "label")?,
        payload_tag: record_string(&fields[3], "payload")?,
    })
}

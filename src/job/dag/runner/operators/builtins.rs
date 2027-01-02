pub(super) fn execute_map(
    node: &super::super::super::JobNode,
    inputs: &[super::super::super::IoValue],
) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let op = super::stage_operation(&node.config)?;
    super::super::super::bridge::fields::ensure_count_at_most(
        inputs.len(),
        super::super::super::bridge::fields::CountLimit(super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES),
        "map input values",
    )?;
    let mut output = Vec::with_capacity(inputs.len());
    for value in inputs {
        super::super::super::bridge::fields::push_bounded(
            &mut output,
            apply_map_op(&op, value)?,
            super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
            "map output values",
        )?;
    }
    Ok(output)
}

fn apply_map_op(
    op: &super::StageOperation,
    value: &super::super::super::IoValue,
) -> super::super::super::Result<super::super::super::IoValue> {
    match op.name.as_str() {
        "identity" => Ok(value.clone()),
        "wrap" | "tag-record" => {
            let label = super::label_argument(op, super::LabelErrors {
                missing: "wrap operation requires label argument",
                not_string: "wrap operation label must be a string",
            })?;
            Ok(crate::codec::record("wrapped", vec![crate::codec::string(&label), value.clone()]))
        }
        "project-field" => {
            let label = super::label_argument(op, super::LabelErrors {
                missing: "project-field operation requires label argument",
                not_string: "project-field label must be a string",
            })?;
            let fields = value.collect_simple_record(&label, Some(1)).ok_or_else(|| {
                super::super::super::Failure::invalid_harness(format!(
                    "project-field did not match record label {label}"
                ))
            })?;
            Ok(crate::codec::value_to_iovalue(&fields[0]))
        }
        other => Err(super::super::super::Failure::invalid_harness(format!("unsupported map operation {other}"))),
    }
}

fn apply_filter_op(
    op: &super::StageOperation,
    value: &super::super::super::IoValue,
) -> super::super::super::Result<bool> {
    match op.name.as_str() {
        "keep-all" => Ok(true),
        "drop-all" => Ok(false),
        "equals" => Ok(op.argument.as_ref().is_some_and(|expected| expected == value)),
        "match-record" => {
            let label = super::label_argument(op, super::LabelErrors {
                missing: "match-record operation requires label argument",
                not_string: "match-record label must be a string",
            })?;
            Ok(value.collect_simple_record(&label, None).is_some())
        }
        other => Err(super::super::super::Failure::invalid_harness(format!("unsupported filter operation {other}"))),
    }
}

pub(super) fn execute_filter(
    node: &super::super::super::JobNode,
    inputs: &[super::super::super::IoValue],
) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let op = super::stage_operation(&node.config)?;
    let mut output = Vec::new();
    for value in inputs {
        if apply_filter_op(&op, value)? {
            super::super::super::bridge::fields::push_bounded(
                &mut output,
                value.clone(),
                super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
                "filter output values",
            )?;
        }
    }
    Ok(output)
}

pub(super) fn execute_reduce(
    node: &super::super::super::JobNode,
    inputs: &[super::super::super::IoValue],
) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let op = super::stage_operation(&node.config)?;
    match op.name.as_str() {
        "count" => {
            let count = super::super::super::bridge::fields::usize_to_u64(inputs.len(), "count reducer input count")?;
            Ok(vec![crate::codec::u64_value(count)])
        }
        "sum-u64" | "sum-integers" => sum_u64(inputs),
        "concat-lists" => concat_lists(inputs),
        other => Err(super::super::super::Failure::invalid_harness(format!("unsupported reduce operation {other}"))),
    }
}

fn sum_u64(inputs: &[super::super::super::IoValue]) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let mut sum = 0_u64;
    for value in inputs {
        sum = sum
            .checked_add(super::super::super::bridge::fields::required_u64_value(value, "sum-u64 input")?)
            .ok_or_else(|| super::super::super::Failure::invalid_harness("sum-u64 reducer overflowed u64"))?;
    }
    Ok(vec![crate::codec::u64_value(sum)])
}

fn concat_lists(
    inputs: &[super::super::super::IoValue],
) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let mut values = Vec::new();
    for value in inputs {
        let Some(items) = value.collect_sequence() else {
            return Err(super::super::super::Failure::invalid_harness("concat-lists reducer requires sequence inputs"));
        };
        for item in items.iter() {
            super::super::super::bridge::fields::push_bounded(
                &mut values,
                crate::codec::value_to_iovalue(item),
                super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
                "concat-list output values",
            )?;
        }
    }
    Ok(vec![crate::codec::sequence(values)])
}

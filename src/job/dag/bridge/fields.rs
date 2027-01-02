//! `IOValue` field readers, writers, and count bounds for the shell's own records and for the
//! selected-sequence registry and captured-authoring text, which the `workload` scope includes
//! unedited because its source text is hashed into canonical job identities.
//!
//! Bounds refuse with the job module's own text (`{label} count {count} exceeds bound {maximum}`).

pub(in super::super) const MAX_JOB_NODES: usize = 256;
pub(in super::super) const MAX_JOB_EDGES: usize = 4_096;
pub(in super::super) const MAX_JOB_ROOTS: usize = MAX_JOB_NODES;
pub(in super::super) const MAX_JOB_REFS: usize = 4_096;
pub(in super::super) const MAX_JOB_STAGE_VALUES: usize = 4_096;

// The `usize` copies the included registry and authoring text need stay equal to the kernel's.
const _: () = assert!(MAX_JOB_NODES as u64 == molten_job_dag_core::limits::MAX_JOB_NODES);
const _: () = assert!(MAX_JOB_EDGES as u64 == molten_job_dag_core::limits::MAX_JOB_EDGES);
const _: () = assert!(MAX_JOB_ROOTS as u64 == molten_job_dag_core::limits::MAX_JOB_ROOTS);
const _: () = assert!(MAX_JOB_REFS as u64 == molten_job_dag_core::limits::MAX_JOB_REFS);
const _: () = assert!(MAX_JOB_STAGE_VALUES as u64 == molten_job_dag_core::limits::MAX_JOB_STAGE_VALUES);

type Cow<'a, T> = std::borrow::Cow<'a, T>;

pub(in super::super) fn simple_record<'a>(
    value: &'a super::super::IoValue,
    label: &str,
    arity: usize,
) -> super::super::Result<Cow<'a, super::super::Record<super::super::Value<super::super::IoValue>>>> {
    value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("expected <{label} ...> with arity {arity}")))
}

pub(in super::super) fn required_sequence<'a>(
    value: &'a super::super::Value<super::super::IoValue>,
    field: &str,
) -> super::super::Result<std::borrow::Cow<'a, [super::super::Value<super::super::IoValue>]>> {
    match crate::codec::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => Ok(std::borrow::Cow::Borrowed(items.as_slice())),
        std::borrow::Cow::Owned(items) => Ok(std::borrow::Cow::Owned(items)),
    }
}

pub(in super::super) fn required_string(
    value: &super::super::Value<super::super::IoValue>,
    field: &str,
) -> super::super::Result<String> {
    crate::codec::required_string_field(value, field)
}

pub(in super::super) fn required_u64_value(value: &super::super::IoValue, field: &str) -> super::super::Result<u64> {
    crate::codec::required_u64_field(value, field)
}

#[derive(Clone, Copy)]
pub(in super::super) struct CountLimit(pub(in super::super) usize);

#[derive(Clone, Copy)]
pub(in super::super) struct CountAddends {
    pub(in super::super) left: usize,
    pub(in super::super) right: usize,
}

pub(in super::super) fn ensure_count_at_most(
    actual: usize,
    limit: CountLimit,
    label: &str,
) -> super::super::Result<()> {
    let maximum = limit.0;
    if actual <= maximum {
        return Ok(());
    }
    Err(super::super::Failure::invalid_harness(format!("{label} count {actual} exceeds bound {maximum}")))
}

pub(in super::super) fn checked_count_sum(
    addends: CountAddends,
    limit: CountLimit,
    label: &str,
) -> super::super::Result<usize> {
    let total = addends
        .left
        .checked_add(addends.right)
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("{label} count overflow")))?;
    ensure_count_at_most(total, limit, label)?;
    Ok(total)
}

pub(in super::super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> super::super::Result<()> {
    checked_count_sum(
        CountAddends {
            left: values.item_count(),
            right: 1,
        },
        CountLimit(maximum),
        label,
    )?;
    values.push_item(value);
    Ok(())
}

pub(in super::super) fn extend_cloned_bounded<T: Clone>(
    values: &mut impl crate::bounded::VecSink<T>,
    incoming: &[T],
    maximum: usize,
    label: &str,
) -> super::super::Result<()> {
    let final_count = checked_count_sum(
        CountAddends {
            left: values.item_count(),
            right: incoming.len(),
        },
        CountLimit(maximum),
        label,
    )?;
    values.reserve_items(final_count.saturating_sub(values.item_count()));
    values.extend_cloned_items(incoming);
    Ok(())
}

pub(in super::super) fn usize_to_u64(value: usize, field: &str) -> super::super::Result<u64> {
    u64::try_from(value)
        .map_err(|error| super::super::Failure::invalid_harness(format!("{field} out of range: {error}")))
}

/// The items of a sequence of stage values.
pub(in super::super) fn sequence_items(
    value: &super::super::Value<super::super::IoValue>,
    label: &str,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let items = required_sequence(value, label)?;
    ensure_count_at_most(items.len(), CountLimit(MAX_JOB_STAGE_VALUES), label)?;
    let mut values = Vec::with_capacity(items.len());
    for item in items.iter() {
        push_bounded(&mut values, crate::codec::value_to_iovalue(item), MAX_JOB_STAGE_VALUES, label)?;
    }
    Ok(values)
}

/// The items of `<label [...]>`, bounded as refs.
pub(in super::super) fn record_sequence_values(
    value: &super::super::Value<super::super::IoValue>,
    label: &str,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let items = required_sequence(&record[0], label)?;
    ensure_count_at_most(items.len(), CountLimit(MAX_JOB_REFS), label)?;
    let mut values = Vec::with_capacity(items.len());
    for item in items.iter() {
        push_bounded(&mut values, crate::codec::value_to_iovalue(item), MAX_JOB_REFS, label)?;
    }
    Ok(values)
}

pub(in super::super) fn refs_sequence(refs: &[String]) -> super::super::IoValue {
    crate::codec::sequence(refs.iter().map(crate::codec::string).collect())
}

pub(in super::super) fn validate_node_id(id: &str) -> super::super::Result<()> {
    molten_job_dag_core::graph::validate_node_id(id).map_err(super::super::bridge::convert::denied)
}

pub(in super::super) fn validate_ref(value_ref: &str, field: crate::codec::FieldLabel<'_>) -> super::super::Result<()> {
    molten_job_dag_core::intake::validate_ref(value_ref, molten_preserves_core::view::FieldLabel(field.0))
        .map_err(super::super::bridge::convert::denied)
}

/// The node with id `node_id`.
pub(in super::super) fn find_job_node<'a>(
    nodes: &'a [super::super::JobNode],
    node_id: &str,
) -> super::super::Result<&'a super::super::JobNode> {
    molten_job_dag_core::ordering::find_stage_node(nodes, node_id).map_err(super::super::bridge::convert::denied)
}

/// The outputs a completed stage published, by its node index.
pub(in super::super) fn indexed_stage_outputs<'a>(
    outputs_by_index: &'a [Option<Vec<super::super::IoValue>>],
    node_index: &super::super::OrderedMap<String, usize>,
    node_id: &str,
) -> super::super::Result<&'a Vec<super::super::IoValue>> {
    let from_index = *node_index.get(node_id).ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job edge input from {node_id} lacks node index"))
    })?;
    outputs_by_index
        .get(from_index)
        .and_then(Option::as_ref)
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("job edge input from {node_id} not available")))
}

/// `pass` when `ok`, otherwise `fail`.
pub(in super::super) const fn status(ok: bool) -> &'static str {
    if ok { "pass" } else { "fail" }
}

pub(in super::super) fn push_check(
    checks: &mut impl crate::bounded::VecSink<(&'static str, &'static str)>,
    name: &'static str,
    ok: bool,
) {
    checks.push_item((name, status(ok)));
}

pub(in super::super) fn checks_with_extra(
    checks: &[(&'static str, &'static str)],
    extra: &[(&'static str, &'static str)],
) -> Vec<(&'static str, &'static str)> {
    let mut merged = checks.to_vec();
    merged.extend_from_slice(extra);
    merged
}

/// The distinct refs in ascending order.
pub(in super::super) fn sorted_unique(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<super::super::OrderedSet<_>>().into_iter().collect()
}

/// A deterministic local placeholder ref for `kind` and `label`.
pub(in super::super) fn local_ref(kind: &str, label: crate::codec::FieldLabel<'_>) -> String {
    molten_job_dag_core::graph::local_ref(kind, molten_preserves_core::view::FieldLabel(label.0))
}

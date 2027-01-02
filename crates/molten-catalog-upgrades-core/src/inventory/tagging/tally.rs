//! Deterministic replay rollup and index labels, in their identity-bearing and legacy arities.

use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::inventory::fields::*;
use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Where one arity of a rollup or index keeps its variable fields.
struct Layout {
    arity: u64,
    identity_refs: Option<usize>,
    divergence: usize,
    report_refs: usize,
    final_state_refs: usize,
}

const ROLLUP_LAYOUTS: [Layout; 2] = [
    Layout {
        arity: 11,
        identity_refs: Some(6),
        divergence: 7,
        report_refs: 0,
        final_state_refs: 0,
    },
    Layout {
        arity: 10,
        identity_refs: None,
        divergence: 6,
        report_refs: 0,
        final_state_refs: 0,
    },
];

const INDEX_LAYOUTS: [Layout; 2] = [
    Layout {
        arity: 16,
        identity_refs: Some(9),
        divergence: 10,
        report_refs: 12,
        final_state_refs: 13,
    },
    Layout {
        arity: 15,
        identity_refs: None,
        divergence: 9,
        report_refs: 11,
        final_state_refs: 12,
    },
];

pub(super) fn rollup_labels(value: &PackedValue) -> Labels {
    let Some((fields, layout)) = matching_layout(value, "deterministic-replay-rollup-v1", &ROLLUP_LAYOUTS) else {
        return Ok(None);
    };
    require_schema(
        &fields[0],
        DETERMINISTIC_REPLAY_ROLLUP_SCHEMA,
        molten_preserves_core::view::FieldLabel("deterministic replay rollup"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    let [total, pass, deny] = counts(fields)?;
    let mut labels = vec![
        "deterministic-replay:rollup".to_string(),
        format!("replay-rollup-decision:{decision}"),
        format!("replay-rollup-total:{total}"),
        format!("replay-rollup-pass:{pass}"),
        format!("replay-rollup-deny:{deny}"),
    ];
    labels.extend(identity_ref_labels(fields, layout, "replay-rollup-identity")?);
    labels.extend(divergence_labels(&fields[layout.divergence], "replay-rollup-divergence")?);
    debug_assert!(layout.arity == 10 || layout.arity == 11);
    debug_assert!(labels.len() >= 5);
    Ok(Some(labels))
}

pub(super) fn index_labels(value: &PackedValue) -> Labels {
    let Some((fields, layout)) = matching_layout(value, "deterministic-replay-index-v1", &INDEX_LAYOUTS) else {
        return Ok(None);
    };
    require_schema(
        &fields[0],
        DETERMINISTIC_REPLAY_INDEX_SCHEMA,
        molten_preserves_core::view::FieldLabel("deterministic replay index"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    let [total, pass, deny] = counts(fields)?;
    let raw_receipt_count = record_u64(&fields[5], "raw-receipt-count")?;
    let rollup_count = record_u64(&fields[6], "rollup-count")?;
    let mut labels = vec![
        "deterministic-replay:index".to_string(),
        format!("replay-decision:{decision}"),
        format!("replay-index-decision:{decision}"),
        format!("replay-index-total:{total}"),
        format!("replay-index-pass:{pass}"),
        format!("replay-index-deny:{deny}"),
        format!("replay-index-raw-receipts:{raw_receipt_count}"),
        format!("replay-index-rollups:{rollup_count}"),
    ];
    labels.extend(divergence_labels(&fields[layout.divergence], "replay-index-divergence")?);
    labels.extend(prefixed_ref_labels(
        &fields[7],
        molten_preserves_core::view::FieldLabel("receipt-refs"),
        "replay-index-receipt",
    )?);
    labels.extend(prefixed_ref_labels(
        &fields[8],
        molten_preserves_core::view::FieldLabel("rollup-refs"),
        "replay-index-rollup",
    )?);
    labels.extend(identity_ref_labels(fields, layout, "replay-index-identity")?);
    labels.extend(prefixed_ref_labels(
        &fields[layout.report_refs],
        molten_preserves_core::view::FieldLabel("report-refs"),
        "replay-index-report",
    )?);
    labels.extend(prefixed_ref_labels(
        &fields[layout.final_state_refs],
        molten_preserves_core::view::FieldLabel("final-state-refs"),
        "replay-index-final-state",
    )?);
    debug_assert!(layout.arity == 15 || layout.arity == 16);
    debug_assert!(labels.len() >= 8);
    Ok(Some(labels))
}

fn matching_layout<'a>(
    value: &'a PackedValue,
    label: &str,
    layouts: &'a [Layout],
) -> Option<(&'a [PackedValue], &'a Layout)> {
    layouts
        .iter()
        .find_map(|layout| value.symbol_record_fields(label, layout.arity).map(|fields| (fields, layout)))
}

/// The total, pass and deny counts at fields 2 through 4.
fn counts(fields: &[PackedValue]) -> crate::failure::Result<[u64; 3]> {
    Ok([
        record_u64(&fields[2], "total-count")?,
        record_u64(&fields[3], "pass-count")?,
        record_u64(&fields[4], "deny-count")?,
    ])
}

fn identity_ref_labels(fields: &[PackedValue], layout: &Layout, prefix: &str) -> crate::failure::Result<Vec<String>> {
    let Some(index) = layout.identity_refs else {
        return Ok(Vec::new());
    };
    let refs = record_ref_sequence(&fields[index], "identity-refs")?;
    let mut labels = Vec::with_capacity(refs.len().saturating_mul(2));
    for reference in refs {
        labels.push(format!("replay-identity-ref:{reference}"));
        labels.push(format!("{prefix}:{reference}"));
    }
    Ok(labels)
}

fn prefixed_ref_labels(
    field: &PackedValue,
    label: molten_preserves_core::view::FieldLabel<'_>,
    prefix: &str,
) -> crate::failure::Result<Vec<String>> {
    let refs = record_ref_sequence(field, label.as_str())?;
    Ok(refs.into_iter().map(|reference| format!("{prefix}:{reference}")).collect())
}

fn divergence_labels(field: &PackedValue, prefix: &str) -> crate::failure::Result<Vec<String>> {
    let count_fields = simple_record(field, "divergence-counts", 1)?;
    let items = required_sequence(&count_fields[0], "divergence-counts")?;
    let mut labels = Vec::with_capacity(items.len());
    for item in items {
        let count = simple_record(item, "divergence-count", 2)?;
        let kind = required_string(&count[0], "divergence kind")?;
        labels.push(format!("{prefix}:{kind}"));
    }
    Ok(labels)
}

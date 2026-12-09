//! Deterministic replay rollup and index labels, in their identity-bearing and legacy arities.

use molten_preserves_core::bounded::VecSink;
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
    require_schema(&fields[0], DETERMINISTIC_REPLAY_ROLLUP_SCHEMA, "deterministic replay rollup")?;
    let decision = record_string(&fields[1], "decision")?;
    let [total, pass, deny] = counts(fields)?;
    let mut labels = vec![
        "deterministic-replay:rollup".to_string(),
        format!("replay-rollup-decision:{decision}"),
        format!("replay-rollup-total:{total}"),
        format!("replay-rollup-pass:{pass}"),
        format!("replay-rollup-deny:{deny}"),
    ];
    push_identity_refs(&mut labels, fields, layout, "replay-rollup-identity")?;
    push_divergences(&mut labels, &fields[layout.divergence], "replay-rollup-divergence")?;
    Ok(Some(labels))
}

pub(super) fn index_labels(value: &PackedValue) -> Labels {
    let Some((fields, layout)) = matching_layout(value, "deterministic-replay-index-v1", &INDEX_LAYOUTS) else {
        return Ok(None);
    };
    require_schema(&fields[0], DETERMINISTIC_REPLAY_INDEX_SCHEMA, "deterministic replay index")?;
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
    push_divergences(&mut labels, &fields[layout.divergence], "replay-index-divergence")?;
    push_refs(&mut labels, &fields[7], "receipt-refs", "replay-index-receipt")?;
    push_refs(&mut labels, &fields[8], "rollup-refs", "replay-index-rollup")?;
    push_identity_refs(&mut labels, fields, layout, "replay-index-identity")?;
    push_refs(&mut labels, &fields[layout.report_refs], "report-refs", "replay-index-report")?;
    push_refs(&mut labels, &fields[layout.final_state_refs], "final-state-refs", "replay-index-final-state")?;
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

fn push_identity_refs(
    labels: &mut impl VecSink<String>,
    fields: &[PackedValue],
    layout: &Layout,
    prefix: &str,
) -> crate::failure::Result<()> {
    let Some(index) = layout.identity_refs else {
        return Ok(());
    };
    for reference in record_ref_sequence(&fields[index], "identity-refs")? {
        labels.push_item(format!("replay-identity-ref:{reference}"));
        labels.push_item(format!("{prefix}:{reference}"));
    }
    Ok(())
}

fn push_refs(
    labels: &mut impl VecSink<String>,
    field: &PackedValue,
    label: &str,
    prefix: &str,
) -> crate::failure::Result<()> {
    let refs = record_ref_sequence(field, label)?;
    labels.extend_items(refs.into_iter().map(|reference| format!("{prefix}:{reference}")));
    Ok(())
}

fn push_divergences(
    labels: &mut impl VecSink<String>,
    field: &PackedValue,
    prefix: &str,
) -> crate::failure::Result<()> {
    let count_fields = simple_record(field, "divergence-counts", 1)?;
    for item in required_sequence(&count_fields[0], "divergence-counts")? {
        let count = simple_record(item, "divergence-count", 2)?;
        let kind = required_string(&count[0], "divergence kind")?;
        labels.push_item(format!("{prefix}:{kind}"));
    }
    Ok(())
}

//! Catalog classification labels for artifacts whose parsers the kernel reaches.
//!
//! Each probe returns `Ok(None)` when the value is not its kind, `Ok(Some(labels))` when it is, and
//! an error when the value has the kind's record shape but a malformed field. The shell's
//! classification table calls these probes, interleaved with its own (artifact, transcript,
//! release and dogfood records), in one fixed order; the first `Some` wins and an error empties
//! the classification, as before the extraction.

use molten_preserves_core::bounded::VecSink;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod holds;
mod lineage;
mod lint;
mod rerun;
mod scrutiny;
mod tally;

pub use holds::retention_core_labels;
pub use holds::retention_execute_audit_labels;
pub use holds::retention_plan_apply_labels;
pub use lineage::provenance_labels;
pub use lineage::upgrade_labels;
pub use lint::octet_baseline_labels;
pub use lint::octet_evidence_labels;
pub use lint::octet_gate_labels;
pub use rerun::replay_labels;
pub use scrutiny::candidate_labels;
pub use scrutiny::retention_tail_labels;

/// A probe's verdict: not this kind, or this kind's labels.
pub type Labels = crate::failure::Result<Option<Vec<String>>>;

/// A kernel classification probe.
pub type Probe = fn(&molten_preserves_core::model::PackedValue) -> Labels;

/// Appends `{prefix}:{value}` when `value` is present.
fn push_optional(labels: &mut impl VecSink<String>, prefix: &str, value: Option<&str>) -> crate::failure::Result<()> {
    if let Some(value) = value {
        push_label(labels, format!("{prefix}:{value}"), "catalog classifications")?;
    }
    Ok(())
}

fn push_label(labels: &mut impl VecSink<String>, label: String, bound: &str) -> crate::failure::Result<()> {
    Ok(molten_preserves_core::bounded::push(labels, label, crate::inventory::MAX_CATALOG_REFS, bound)?)
}

/// Appends `{prefix}:{value}` for every value.
fn push_each(
    labels: &mut impl VecSink<String>,
    prefix: &str,
    values: &[String],
    bound: &str,
) -> crate::failure::Result<()> {
    values.iter().try_for_each(|value| push_label(labels, format!("{prefix}:{value}"), bound))
}

/// Appends the optional kind, class, action and subsystem labels retention candidates carry.
fn push_candidate_scope(labels: &mut impl VecSink<String>, scope: [Option<&str>; 4]) -> crate::failure::Result<()> {
    let [kind, class, action, subsystem] = scope;
    push_optional(labels, "retention-kind", kind)?;
    push_optional(labels, "retention-class", class)?;
    push_optional(labels, "retention-action", action)?;
    push_optional(labels, "retention-subsystem", subsystem)
}

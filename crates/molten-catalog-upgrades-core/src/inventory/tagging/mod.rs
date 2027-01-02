//! Catalog classification labels for artifacts whose parsers the kernel reaches.
//!
//! Each probe returns `Ok(None)` when the value is not its kind, `Ok(Some(labels))` when it is, and
//! an error when the value has the kind's record shape but a malformed field. The shell's
//! classification table calls these probes, interleaved with its own (artifact, transcript,
//! release and dogfood records), in one fixed order; the first `Some` wins and an error empties
//! the classification, as before the extraction.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod holds;
mod lineage;
mod lint;
mod rerun;
mod scrutiny;
mod tally;

pub use holds::*;
pub use lineage::*;
pub use lint::*;
pub use rerun::*;
pub use scrutiny::*;

/// A probe's verdict: not this kind, or this kind's labels.
pub type Labels = crate::failure::Result<Option<Vec<String>>>;

/// A kernel classification probe.
pub type Probe = fn(&molten_preserves_core::model::PackedValue) -> Labels;

fn extend_bounded(
    mut labels: Vec<String>,
    extra: impl IntoIterator<Item = String>,
    bound: &str,
) -> crate::failure::Result<Vec<String>> {
    labels.extend(extra);
    molten_preserves_core::bounded::ensure_count_at_most(labels.len(), crate::inventory::MAX_CATALOG_REFS, bound)?;
    Ok(labels)
}

/// Appends `{prefix}:{value}` for every present `(prefix, value)` pair with borrowed values.
fn with_optional_refs<'a>(
    labels: Vec<String>,
    entries: impl IntoIterator<Item = (&'static str, Option<&'a str>)>,
) -> crate::failure::Result<Vec<String>> {
    let extra = entries.into_iter().filter_map(|(prefix, value)| value.map(|value| format!("{prefix}:{value}")));
    extend_bounded(labels, extra, "catalog classifications")
}

/// Appends `{prefix}:{value}` for every value.
fn with_each(
    labels: Vec<String>,
    prefix: molten_preserves_core::view::FieldLabel<'_>,
    values: &[String],
    bound: &str,
) -> crate::failure::Result<Vec<String>> {
    let prefix = prefix.as_str();
    extend_bounded(labels, values.iter().map(|value| format!("{prefix}:{value}")), bound)
}

/// Appends the optional kind, class, action and subsystem labels retention candidates carry.
fn with_candidate_scope(labels: Vec<String>, scope: [Option<&str>; 4]) -> crate::failure::Result<Vec<String>> {
    let [kind, class, action, subsystem] = scope;
    with_optional_refs(labels, [
        ("retention-kind", kind),
        ("retention-class", class),
        ("retention-action", action),
        ("retention-subsystem", subsystem),
    ])
}

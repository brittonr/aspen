//! Builders for the fields of canonical job records that `molten_preserves_core::build` does not
//! already provide.

use molten_preserves_core::build::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type PackedValue = molten_preserves_core::model::PackedValue;

/// `<none>` or `<some "...">` for an optional string.
pub(crate) fn optional_text_value(value: Option<&str>) -> PackedValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

/// A sequence of strings, in the given order.
pub(crate) fn strings_value<S: AsRef<str>>(values: &[S]) -> PackedValue {
    sequence(values.iter().map(string).collect())
}

/// `[<port name <none>> ...]`.
pub(crate) fn ports_sequence(ports: &[String]) -> PackedValue {
    sequence(ports.iter().map(|port| record("port", vec![string(port), record("none", Vec::new())])).collect())
}

/// `<checks [<check name "pass"> ...]>`.
pub(crate) fn passing_checks(names: &[&str]) -> PackedValue {
    checks_value(&names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>())
}

/// The distinct refs in ascending order.
pub(crate) fn sorted_unique(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<alloc::collections::BTreeSet<_>>().into_iter().collect()
}

/// `refs_sequence` over the distinct refs in ascending order.
pub(crate) fn sorted_refs_value(refs: &[String]) -> PackedValue {
    refs_sequence(&sorted_unique(refs))
}

/// A deterministic local placeholder ref for `kind` and `label`.
pub fn local_ref(kind: &str, label: &str) -> String {
    canonical_hash(&record("job-dag-local-ref", vec![string(kind), string(label)]))
}

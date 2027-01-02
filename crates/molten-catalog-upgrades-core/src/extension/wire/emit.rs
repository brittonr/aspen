//! Value builders for plugin record fields.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::extension::vocab::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `<label value>`.
pub(crate) fn tagged(label: &str, value: PackedValue) -> PackedValue {
    record(label, vec![value])
}

/// `<label "text">`.
pub(crate) fn tagged_text(label: molten_preserves_core::view::FieldLabel<'_>, text: &str) -> PackedValue {
    tagged(label.as_str(), string(text))
}

/// `["text" ...]`.
pub(crate) fn texts(values: &[String]) -> PackedValue {
    sequence(values.iter().map(string).collect())
}

/// The check status of a requirement: `pass` when it holds, `fail` otherwise.
pub(crate) fn status(is_met: bool) -> &'static str {
    if is_met {
        PLUGIN_DECISION_PASS
    } else {
        PLUGIN_CHECK_FAIL
    }
}

/// `pass` when no diagnostic was raised, `deny` otherwise.
pub(crate) fn verdict_of(diagnostics: &[String]) -> &'static str {
    if diagnostics.is_empty() {
        PLUGIN_DECISION_PASS
    } else {
        PLUGIN_DECISION_DENY
    }
}

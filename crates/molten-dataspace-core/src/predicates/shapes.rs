//! The bounded record pattern form.
//!
//! A record pattern declares a record label and a set of declared field positions. The candidate
//! is matched with the at-least rule: undeclared positions are ignored, a missing or mistyped
//! declared position fails the match, and the bindings are produced in declared position order. A
//! failed sub-pattern discards the bindings the visit produced so far.
//!
//! The form is admitted for routing only. It never computes an identity, a receipt hash, or a
//! canonical value ref.
// r[impl molten.runtime_spine.record_pattern_subset]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use super::matcher::*;
use crate::datum::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const RUNTIME_PATTERN_RECORD_LABEL: &str = "runtime-pattern-record-v1";
pub(crate) const PATTERN_RECORD_ARITY: u64 = 2;
const PATTERN_RECORD_ENTRY_ARITY: u64 = 2;
const MAX_PATTERN_RECORD_ENTRIES: usize = 16;
pub(crate) const MAX_PATTERN_RECORD_DEPTH: usize = 4;

/// One declared field position of a record pattern.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordPatternEntry {
    /// The declared field position of the candidate record.
    pub position: usize,
    /// The sub-pattern the declared position must match.
    pub pattern: Box<RuntimePattern>,
}

/// A record pattern read from its AST form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPattern {
    pub label: String,
    pub entries: Vec<RecordPatternEntry>,
}

/// Read the record pattern AST form.
pub fn record_pattern_from_ast(value: &PackedValue) -> Result<Option<RecordPattern>> {
    let Some(fields) = value.symbol_record_fields(RUNTIME_PATTERN_RECORD_LABEL, PATTERN_RECORD_ARITY) else {
        return Ok(None);
    };
    let label = required_string_field(&fields[0], "record pattern label")?;
    if label.is_empty() {
        return Err(pattern_error("runtime record pattern label must not be empty".into()));
    }
    let entry_values = required_sequence_field(&fields[1], "record pattern entries")?;
    let entries = entry_values.iter().map(record_pattern_entry).collect::<Result<Vec<_>>>()?;
    Ok(Some(RecordPattern { label, entries }))
}

fn record_pattern_entry(entry_value: &PackedValue) -> Result<RecordPatternEntry> {
    let entry_fields = entry_value
        .symbol_record_fields("entry", PATTERN_RECORD_ENTRY_ARITY)
        .ok_or_else(|| pattern_error("runtime record pattern entry is not a declared entry".into()))?;
    let position = crate::packed::as_u64(&entry_fields[0])
        .ok_or_else(|| pattern_error("runtime record pattern entry position must be an unsigned integer".into()))?
        .map_err(|error| pattern_error(format!("runtime record pattern entry position is out of range: {error}")))?;
    let position = usize::try_from(position)
        .map_err(|_| pattern_error("runtime record pattern entry position exceeds the platform bound".into()))?;
    let sub_pattern = RuntimePattern::from_ast_value(&entry_fields[1])?;
    Ok(RecordPatternEntry {
        position,
        pattern: Box::new(sub_pattern),
    })
}

/// The AST value of a record pattern.
pub fn record_pattern_to_value(label: &str, entries: &[RecordPatternEntry]) -> PackedValue {
    let entry_values = entries
        .iter()
        .map(|entry| record("entry", vec![u64_value(entry.position as u64), entry.pattern.to_value()]))
        .collect();
    record(RUNTIME_PATTERN_RECORD_LABEL, vec![string(label), sequence(entry_values)])
}

/// Validate the admitted record pattern form and its bounds.
pub fn record_pattern_validate(label: &str, entries: &[RecordPatternEntry]) -> Result<()> {
    if label.is_empty() {
        return Err(pattern_error("runtime record pattern label must not be empty".into()));
    }
    if entries.is_empty() {
        return Err(pattern_error("runtime record pattern must declare at least one position".into()));
    }
    if entries.len() > MAX_PATTERN_RECORD_ENTRIES {
        return Err(pattern_error(format!(
            "runtime record pattern declares more than {MAX_PATTERN_RECORD_ENTRIES} positions"
        )));
    }
    let mut previous: Option<usize> = None;
    for entry in entries {
        if previous.is_some_and(|previous| entry.position <= previous) {
            return Err(pattern_error("runtime record pattern positions must increase in Preserves order".into()));
        }
        previous = Some(entry.position);
        entry.pattern.validate()?;
    }
    debug_assert!(!label.is_empty());
    debug_assert!(previous.is_some());
    Ok(())
}

/// The nesting depth of a pattern, counting the record forms.
pub(crate) fn record_pattern_depth(pattern: &RuntimePattern) -> usize {
    let mut max_depth = 0_usize;
    let mut stack = vec![(pattern, 0_usize)];
    while let Some((current, depth)) = stack.pop() {
        match current {
            RuntimePattern::Exact(_) | RuntimePattern::Wildcard { .. } => {
                max_depth = max_depth.max(depth);
            }
            RuntimePattern::Record { entries, .. } => {
                let next_depth = depth.saturating_add(1);
                max_depth = max_depth.max(next_depth);
                for entry in entries {
                    stack.push((&entry.pattern, next_depth));
                }
            }
        }
    }
    max_depth
}

/// Match a candidate against a record pattern.
///
/// The candidate must be a record with the declared label. Each declared position must be present
/// and must match its sub-pattern. Positions the pattern does not declare are ignored.
pub fn record_pattern_matches(
    label: &str,
    entries: &[RecordPatternEntry],
    value: &RuntimeValue,
) -> Result<(bool, PatternBindings)> {
    let Some(fields) = crate::packed::symbol_record_any(value.as_packed(), label) else {
        return Ok((false, Vec::new()));
    };
    let mut bindings: PatternBindings = Vec::new();
    for entry in entries {
        let Some(field) = fields.get(entry.position) else {
            return Ok((false, Vec::new()));
        };
        let (matched, mut entry_bindings) = entry.pattern.matches_value(&RuntimeValue::new(field.clone()))?;
        if !matched {
            return Ok((false, Vec::new()));
        }
        bindings.append(&mut entry_bindings);
    }
    Ok((true, bindings))
}

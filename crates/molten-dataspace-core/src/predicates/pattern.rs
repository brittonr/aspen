//! Routing patterns: exact values, wildcard bindings and bounded record patterns.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::view::record_content_ref_string;
use molten_preserves_core::view::required_string_field;

use super::record_pattern::MAX_PATTERN_RECORD_DEPTH;
use super::record_pattern::PATTERN_RECORD_ARITY;
use super::record_pattern::RUNTIME_PATTERN_RECORD_LABEL;
use super::record_pattern::RecordPatternEntry;
use super::record_pattern::record_pattern_depth;
use super::record_pattern::record_pattern_from_ast;
use super::record_pattern::record_pattern_matches;
use super::record_pattern::record_pattern_to_value;
use super::record_pattern::record_pattern_validate;
use crate::error::DataspaceError;
use crate::error::Result;
use crate::packed::is_symbol_record;
use crate::value::RuntimeValue;

const RUNTIME_PATTERN_EXACT_LABEL: &str = "runtime-pattern-exact-v1";
const RUNTIME_PATTERN_WILDCARD_LABEL: &str = "runtime-pattern-wildcard-v1";
const PATTERN_EXACT_ARITY: u64 = 2;
const PATTERN_WILDCARD_ARITY: u64 = 1;
const MAX_PATTERN_BINDING_BYTES: usize = 128;

/// The bindings a match produced: binding name and the matched value's ref, in declared order.
pub type PatternBindings = Vec<(String, String)>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuntimePattern {
    Exact(RuntimeValue),
    Wildcard {
        binding: String,
    },
    /// A bounded record pattern: a record label and its declared positions.
    Record {
        label: String,
        entries: Vec<RecordPatternEntry>,
    },
}

pub(crate) fn pattern_error(message: String) -> DataspaceError {
    DataspaceError::Pattern(message)
}

impl RuntimePattern {
    pub fn exact(value: RuntimeValue) -> Self {
        Self::Exact(value)
    }

    pub fn wildcard(binding: impl Into<String>) -> Self {
        Self::Wildcard {
            binding: binding.into(),
        }
    }

    /// A record pattern over the declared field positions of a record.
    pub fn record(label: impl Into<String>, entries: Vec<RecordPatternEntry>) -> Self {
        Self::Record {
            label: label.into(),
            entries,
        }
    }

    // r[impl molten.preserves_boundary_codegen.pattern_ast]
    pub fn from_ast_value(value: &PackedValue) -> Result<Self> {
        if let Some(fields) = value.symbol_record_fields(RUNTIME_PATTERN_EXACT_LABEL, PATTERN_EXACT_ARITY) {
            return exact_from_ast(&fields[0], &fields[1]);
        }
        if let Some(fields) = value.symbol_record_fields(RUNTIME_PATTERN_WILDCARD_LABEL, PATTERN_WILDCARD_ARITY) {
            let binding = required_string_field(&fields[0], "pattern binding")?;
            validate_pattern_binding(&binding)?;
            return Ok(Self::Wildcard { binding });
        }
        if let Some(record_pattern) = record_pattern_from_ast(value)? {
            return Ok(Self::Record {
                label: record_pattern.label,
                entries: record_pattern.entries,
            });
        }
        Err(pattern_error("unsupported Preserves routing pattern AST form".into()))
    }

    pub fn from_observe_value(value: &RuntimeValue) -> Result<Self> {
        let source = value.as_packed();
        let is_pattern_ast = is_symbol_record(source, RUNTIME_PATTERN_EXACT_LABEL, PATTERN_EXACT_ARITY)
            || is_symbol_record(source, RUNTIME_PATTERN_WILDCARD_LABEL, PATTERN_WILDCARD_ARITY)
            || is_symbol_record(source, RUNTIME_PATTERN_RECORD_LABEL, PATTERN_RECORD_ARITY);
        if is_pattern_ast {
            Self::from_ast_value(source)
        } else {
            Ok(Self::Exact(value.clone()))
        }
    }

    pub fn to_value(&self) -> PackedValue {
        match self {
            Self::Exact(value) => record(RUNTIME_PATTERN_EXACT_LABEL, vec![
                value.as_packed().clone(),
                record("value-ref", vec![string(value.value_ref())]),
            ]),
            Self::Wildcard { binding } => record(RUNTIME_PATTERN_WILDCARD_LABEL, vec![string(binding)]),
            Self::Record { label, entries } => record_pattern_to_value(label, entries),
        }
    }

    pub fn pattern_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Exact(_) => Ok(()),
            Self::Wildcard { binding } => validate_pattern_binding(binding),
            Self::Record { label, entries } => {
                record_pattern_validate(label, entries)?;
                if record_pattern_depth(self) > MAX_PATTERN_RECORD_DEPTH {
                    return Err(pattern_error(format!(
                        "runtime record pattern nests deeper than {MAX_PATTERN_RECORD_DEPTH} records"
                    )));
                }
                Ok(())
            }
        }
    }

    pub fn matches_value(&self, value: &RuntimeValue) -> Result<(bool, PatternBindings)> {
        match self {
            Self::Exact(expected) => Ok((expected == value, Vec::new())),
            Self::Wildcard { binding } => {
                validate_pattern_binding(binding)?;
                Ok((true, vec![(binding.clone(), value.value_ref().to_string())]))
            }
            Self::Record { label, entries } => record_pattern_matches(label, entries, value),
        }
    }
}

fn exact_from_ast(pattern_value: &PackedValue, declared: &PackedValue) -> Result<RuntimePattern> {
    let runtime_value = RuntimeValue::new(pattern_value.clone());
    let declared_ref = record_content_ref_string(declared, "value-ref", "pattern value ref")?;
    if declared_ref != runtime_value.value_ref() {
        return Err(pattern_error(format!(
            "runtime pattern exact value-ref mismatch: expected {declared_ref}, got {}",
            runtime_value.value_ref()
        )));
    }
    Ok(RuntimePattern::Exact(runtime_value))
}

fn validate_pattern_binding(binding: &str) -> Result<()> {
    if binding.is_empty() {
        return Err(pattern_error("runtime pattern binding must not be empty".into()));
    }
    if binding.len() > MAX_PATTERN_BINDING_BYTES {
        return Err(pattern_error(format!("runtime pattern binding exceeds {MAX_PATTERN_BINDING_BYTES} bytes")));
    }
    if !binding.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
        return Err(pattern_error(
            "runtime pattern binding must use ASCII alphanumeric, underscore, or dash bytes".into(),
        ));
    }
    Ok(())
}

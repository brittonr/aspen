//! Admission rules for protocol names, identifiers, references, and bounds.
//!
//! Each rule refuses with the exact diagnostic the shell reported before the kernel existed.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;

/// Protocol manifests hold at most this many roles, labels, payloads, branches, or refs.
pub const MAX_PROTOCOL_ITEMS: usize = 1024;
/// Protocol scripts, local states, and session gates hold at most this many steps.
pub const MAX_PROTOCOL_STEPS: usize = 256;

const _: () = assert!(MAX_PROTOCOL_ITEMS > 0);
const _: () = assert!(MAX_PROTOCOL_STEPS > 0);

mod scalars {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    type KernelError = crate::denial::KernelError;
    type Result<T, E = KernelError> = crate::denial::Result<T, E>;

    /// A protocol name: non-empty ASCII alphanumerics plus `:`, `-`, `_`, and `.`.
    pub fn validate_name(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
        let has_valid_chars = value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == ':' || ch == '-' || ch == '_' || ch == '.');
        if !value.is_empty() && has_valid_chars {
            return Ok(());
        }
        Err(KernelError::artifact(format!("invalid {}: {value}", label.as_str())))
    }

    struct PrefixedIdRule<'a> {
        prefix: &'a str,
        label: &'a str,
    }

    fn require_prefixed_id(value: &str, rule: PrefixedIdRule<'_>) -> Result<()> {
        if value.starts_with(rule.prefix) {
            return Ok(());
        }
        Err(KernelError::artifact(format!("expected {} {}, got {value}", rule.prefix, rule.label)))
    }

    pub fn validate_exchange_id(value: &str) -> Result<()> {
        require_prefixed_id(value, PrefixedIdRule {
            prefix: "proto:",
            label: "protocol id",
        })
    }

    pub fn validate_conversation_id(value: &str) -> Result<()> {
        require_prefixed_id(value, PrefixedIdRule {
            prefix: "session:",
            label: "protocol session id",
        })
    }

    pub fn validate_direction(value: &str) -> Result<()> {
        if value == "send" || value == "recv" {
            return Ok(());
        }
        Err(KernelError::artifact(format!("unsupported protocol local action direction {value}")))
    }

    pub fn validate_gate_decision(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
        if matches!(value, "pass" | "deny") {
            return Ok(());
        }
        Err(KernelError::artifact(format!("unsupported {} {value}", label.as_str())))
    }
}

pub use self::scalars::*;

/// Bounded, individually valid, pairwise distinct names.
pub fn validate_unique_names(values: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(
        CountBound {
            actual: values.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        label,
    )?;
    let field_label = molten_preserves_core::view::FieldLabel(label);
    for value in values {
        validate_name(value, field_label)?;
    }
    for (index, left) in values.iter().enumerate() {
        if values.iter().skip(index.saturating_add(1)).any(|right| left == right) {
            return Err(KernelError::artifact(format!("duplicate {label} entry {left}")));
        }
    }
    Ok(())
}

/// Pairwise distinct choice branch labels.
pub fn validate_unique_branch_labels(branches: &[crate::manifest::BranchInput]) -> Result<()> {
    for (index, left) in branches.iter().enumerate() {
        if branches.iter().skip(index.saturating_add(1)).any(|right| left.label == right.label) {
            return Err(KernelError::artifact(format!("duplicate protocol branch label {}", left.label)));
        }
    }
    Ok(())
}

pub fn require_member(
    value: &str,
    values: &[String],
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    if values.iter().any(|item| item == value) {
        return Ok(());
    }
    Err(KernelError::artifact(format!("unknown {}: {value}", label.as_str())))
}

/// A canonical `blake3:` content ref.
// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub fn require_ref(reference: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        KernelError::artifact(format!(
            "expected canonical content ref for {}, got {reference}: {}",
            label.as_str(),
            ref_issue(reference, issue).rendered()
        ))
    })
}

/// A bounded list of canonical content refs.
pub fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(
        CountBound {
            actual: refs.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        label,
    )?;
    let field_label = molten_preserves_core::view::FieldLabel(label);
    for reference in refs {
        require_ref(reference, field_label)?;
    }
    Ok(())
}

/// Actual count and maximum bound checked by [`ensure_count_at_most`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct CountBound {
    pub(crate) actual: usize,
    pub(crate) maximum: usize,
}

/// The protocol count bound: at most `bound.maximum` items, or a `{label} count .. exceeds bound
/// ..` denial.
pub(crate) fn ensure_count_at_most(bound: CountBound, label: &str) -> Result<()> {
    if bound.actual <= bound.maximum {
        return Ok(());
    }
    Err(KernelError::artifact(format!("{label} count {} exceeds bound {}", bound.actual, bound.maximum)))
}

/// The refusal a content-ref check reports for `reference`, as the shell's reference rule
/// renders it.
pub fn ref_issue(reference: &str, issue: molten_preserves_core::identity::RefError) -> KernelError {
    KernelError::artifact(format!("{issue}, got {reference}"))
}

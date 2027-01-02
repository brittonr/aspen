//! Redaction: replacing a value that carries secret markers with a redaction marker bound to a
//! gate-preserving transform receipt.
//!
//! A value carries a secret marker exactly when its Preserves text form (without annotations)
//! contains `<` followed by one of [`SENSITIVE_RECORD_LABELS`]. The scan below decides that
//! structurally, without rendering text: the text writer puts `<` only at a record's start, where
//! the label follows directly and renders bare only when it matches the writer's bare-symbol
//! alphabet, or inside a string or quoted symbol, whose escapes never produce `<` or a label
//! character. Byte strings render as base64 and never contain `<`.
//!
//! The marker's reason names the first structural sensitive marker met walking sets and
//! dictionaries in Preserves value order. A `PackedValue` keeps them in canonical byte order, where
//! a shorter label or key sorts first, and this crate has no value-order comparator, so the caller
//! supplies that marker from its own value model.

use molten_preserves_core::build::*;
use molten_preserves_core::inspect::*;
use molten_preserves_core::model::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::lexicon::*;
use crate::vault::rules::*;
use crate::vault::*;

/// Record labels, symbols, and strings: every token whose text can hold `<`.
const TEXT_SCOPE: TokenScope = TokenScope {
    record_labels: true,
    symbols: true,
    strings: true,
    byte_strings: false,
    content_refs: false,
};

/// The text form is unbounded, so the scan that stands in for it is too.
const UNBOUNDED: TraversalLimits = TraversalLimits {
    max_nodes: u64::MAX,
    max_depth: u64::MAX,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedValue {
    pub value: PackedValue,
    pub marker: Option<RedactionMarker>,
    pub transform_receipt: Option<RedactionTransformReceipt>,
}

fn scan_failure(error: TraversalError) -> KernelError {
    KernelError::invalid_harness(error.to_string())
}

/// Whether the text writer renders `symbol` without quotes.
fn is_bare_symbol(symbol: &str) -> bool {
    symbol
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "-~!$%^&*?_=+/.|".contains(character))
}

/// Whether a record whose label is `symbol` renders as `<label...`.
fn is_marker_label(symbol: &str) -> bool {
    SENSITIVE_RECORD_LABELS.iter().any(|label| symbol.starts_with(label)) && is_bare_symbol(symbol)
}

/// Whether string or symbol content contains `<label`.
fn has_marker_text(text: &str) -> bool {
    text.split('<')
        .skip(1)
        .any(|rest| SENSITIVE_RECORD_LABELS.iter().any(|label| rest.starts_with(label)))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn contains_secret_marker(value: &PackedValue) -> Result<bool> {
    let found = molten_preserves_core::inspect::find_match(value, TEXT_SCOPE, UNBOUNDED, |kind, token| match kind {
        TokenKind::RecordLabel => is_marker_label(token),
        TokenKind::Symbol | TokenKind::String => has_marker_text(token),
        TokenKind::ByteString | TokenKind::ContentRef => false,
    });
    Ok(found.map_err(scan_failure)?.is_some())
}

/// The marker reason: the first structural sensitive marker, folded onto the reasons a marker
/// admits. Strings that only look like markers are not structural.
fn redaction_reason(first_sensitive_marker: Option<String>) -> String {
    match first_sensitive_marker {
        Some(marker) if matches!(marker.as_str(), "credential" | "private" | "encrypted-ref") => marker,
        Some(_) | None => "secret".to_string(),
    }
}

struct RedactionSeed<'a> {
    source_ref: &'a str,
    profile_ref: &'a str,
}

fn redaction_seed_ref(seed: RedactionSeed<'_>, policy_refs: &[String]) -> String {
    canonical_hash(&record("redaction-receipt-seed-v1", vec![
        record("source", vec![string(seed.source_ref)]),
        record("profile", vec![string(seed.profile_ref)]),
        record("policy", vec![refs_sequence(policy_refs)]),
    ]))
}

pub fn redacted_value<E: From<KernelError>>(
    value: &PackedValue,
    redaction_profile_ref: Option<&str>,
    first_sensitive_marker: impl FnOnce() -> Result<Option<String>, E>,
) -> Result<PackedValue, E> {
    Ok(redacted_view(value, redaction_profile_ref, first_sensitive_marker)?.value)
}

/// `value` itself when it carries no secret marker; otherwise its redaction marker, with the
/// marker and the gate-preserving transform receipt that produced it.
///
/// `first_sensitive_marker` yields the token of the first record label or symbol of `value` that
/// names a structural sensitive marker, walking sets and dictionaries in Preserves value order. It
/// runs only when the value is redacted, after the profile ref is admitted, and its error is
/// returned unchanged.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn redacted_view<E: From<KernelError>>(
    value: &PackedValue,
    redaction_profile_ref: Option<&str>,
    first_sensitive_marker: impl FnOnce() -> Result<Option<String>, E>,
) -> Result<RedactedValue, E> {
    if !contains_secret_marker(value)? {
        return Ok(RedactedValue {
            value: value.clone(),
            marker: None,
            transform_receipt: None,
        });
    }
    let source_ref = canonical_hash(value);
    let policy_refs = vec![DEFAULT_REDACTION_POLICY.to_string()];
    let profile_ref = redaction_profile_ref.unwrap_or(DEFAULT_REDACTION_PROFILE).to_string();
    validate_ref(&profile_ref, molten_preserves_core::view::FieldLabel("redaction profile ref"))?;
    let marker_value = redaction_marker_value(&RedactionMarkerInput {
        reason: redaction_reason(first_sensitive_marker()?),
        commitment_ref: source_ref.clone(),
        schema_ref: fixture_ref("redacted-source-schema"),
        path_ref: fixture_ref(&format!("redaction-path:{source_ref}")),
        policy_refs: policy_refs.clone(),
        receipt_ref: redaction_seed_ref(
            RedactionSeed {
                source_ref: &source_ref,
                profile_ref: &profile_ref,
            },
            &policy_refs,
        ),
    })?;
    let marker = parse_redaction_marker(&marker_value)?;
    let transform_value = redaction_transform_receipt_value(&RedactionTransformInput {
        source_ref,
        output_ref: canonical_hash(&marker.value),
        policy_refs,
        profile_ref,
        marker_refs: vec![marker.marker_ref.clone()],
        is_gate_preserving: true,
        diagnostics: Vec::new(),
    })?;
    let transform_receipt = parse_redaction_transform_receipt(&transform_value)?;
    debug_assert!(!marker.marker_ref.is_empty());
    debug_assert!(transform_receipt.is_gate_preserving);
    Ok(RedactedValue {
        value: marker_value,
        marker: Some(marker),
        transform_receipt: Some(transform_receipt),
    })
}

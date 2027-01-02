//! Short-id resolution over the visible candidate refs the shell walked.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;
use molten_preserves_core::view::*;

use crate::failure::*;
use crate::inventory::fields::*;
use crate::inventory::records::frames::*;
use crate::inventory::scope::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type RefError = molten_preserves_core::identity::RefError;

#[octet::sealed_enum]
enum Prefix<'a> {
    FullRef,
    Hex(&'a str),
    Deny(String),
}

struct Outcome {
    decision: &'static str,
    full_ref: Option<String>,
    diagnostics: Vec<String>,
}

/// Resolves `input.prefix` against `visible_candidates`, the sorted visible refs the shell walked.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn resolve_short_id(input: &ShortIdInput, visible_candidates: Vec<String>) -> Result<ShortIdResolution> {
    validate_visibility(&input.visibility)?;
    validate_non_empty(&input.prefix, molten_preserves_core::view::FieldLabel("catalog short id prefix"))?;
    let query_ref = canonical_hash(&short_id_query(&input.prefix, &input.visibility)?);
    let prefix = classify(&input.prefix);
    let candidates = matching(&prefix, visible_candidates, &input.prefix, input.min_chars);
    let outcome = decide(&prefix, &candidates, input.min_chars);
    let value = resolution_value(&input.prefix, &candidates, &outcome)?;
    let checks = [
        ("short-id-minimum", minimum_status(&prefix, input.min_chars)),
        ("ambiguity-denial", if candidates.len() <= 1 { "pass" } else { "fail" }),
        ("visible-candidates-only", "pass"),
    ];
    let result = result_value(
        ResultHeader {
            query_ref: &query_ref,
            decision: outcome.decision,
        },
        core::slice::from_ref(&value),
        &outcome.diagnostics,
        &checks,
    )?;
    let result_ref = canonical_hash(&result);
    let receipt_value = resolution_receipt(
        ResolutionRefs {
            query_ref: &query_ref,
            result_ref: &result_ref,
        },
        &candidates,
        &outcome,
    )?;
    debug_assert!(!query_ref.is_empty());
    debug_assert_eq!(outcome.decision == "pass", outcome.full_ref.is_some());
    Ok(ShortIdResolution {
        prefix: input.prefix.clone(),
        full_ref: outcome.full_ref,
        candidates,
        decision: outcome.decision.to_string(),
        value,
        receipt_value,
    })
}

/// The full ref `reference` names directly, `None` when it is a short id to resolve; a hidden or
/// malformed full ref is denied.
pub fn full_reference(reference: &str, visibility: &VisibilityInput) -> Result<Option<String>> {
    match classify(reference) {
        Prefix::FullRef if visibility.hidden_refs.iter().any(|hidden| hidden == reference) => {
            Err(KernelError::invalid_harness(format!("catalog ref {reference} is hidden")))
        }
        Prefix::FullRef => Ok(Some(reference.to_string())),
        Prefix::Deny(message) if molten_preserves_core::identity::has_ref_prefix(reference) => {
            Err(KernelError::invalid_harness(message))
        }
        Prefix::Hex(_) | Prefix::Deny(_) => Ok(None),
    }
}

fn short_id_query(prefix: &str, visibility: &VisibilityInput) -> Result<PackedValue> {
    query_value(&QueryValueInput {
        operation: "short-id",
        root_refs: &[],
        include_dependencies: false,
        include_dependents: false,
        filters: &[Filter::Text(prefix.to_string())],
        visibility,
        render_mode: "resolution",
        include_payload: false,
    })
}

fn malformed(prefix: &str, error: RefError) -> String {
    format!("malformed full content ref: {NESTED_INVALID_HARNESS_PREFIX}{error}, got {prefix}")
}

fn classify(prefix: &str) -> Prefix<'_> {
    if let Err(error) = molten_preserves_core::identity::validate_ref(prefix) {
        if molten_preserves_core::identity::has_ref_prefix(prefix) {
            return Prefix::Deny(malformed(prefix, error));
        }
        if !prefix.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
            return Prefix::Deny("short id prefix must use lowercase hex characters".to_string());
        }
        return Prefix::Hex(prefix);
    }
    Prefix::FullRef
}

fn matching(prefix: &Prefix<'_>, candidates: Vec<String>, input_prefix: &str, min_chars: usize) -> Vec<String> {
    match prefix {
        Prefix::FullRef => candidates.into_iter().filter(|candidate| candidate == input_prefix).collect(),
        Prefix::Hex(hex) if hex.len() >= min_chars => candidates
            .into_iter()
            .filter(|candidate| {
                molten_preserves_core::identity::ref_digest(candidate).is_ok_and(|digest| digest.starts_with(*hex))
            })
            .collect(),
        Prefix::Hex(_) | Prefix::Deny(_) => Vec::new(),
    }
}

fn denied(diagnostic: String) -> Outcome {
    Outcome {
        decision: "deny",
        full_ref: None,
        diagnostics: vec![diagnostic],
    }
}

fn decide(prefix: &Prefix<'_>, candidates: &[String], min_chars: usize) -> Outcome {
    match (prefix, candidates) {
        (Prefix::Deny(message), _) => denied(message.clone()),
        (Prefix::Hex(hex), _) if hex.len() < min_chars => {
            denied(format!("short id prefix requires at least {min_chars} hex characters"))
        }
        (_, [only]) => Outcome {
            decision: "pass",
            full_ref: Some(only.clone()),
            diagnostics: Vec::new(),
        },
        (_, []) => denied("short id prefix matched no visible refs".to_string()),
        (_, many) => denied(format!("short id prefix is ambiguous across {} visible refs", many.len())),
    }
}

fn minimum_status(prefix: &Prefix<'_>, min_chars: usize) -> &'static str {
    match prefix {
        Prefix::FullRef => "pass",
        Prefix::Hex(hex) if hex.len() >= min_chars => "pass",
        Prefix::Hex(_) | Prefix::Deny(_) => "fail",
    }
}

fn resolution_value(prefix: &str, candidates: &[String], outcome: &Outcome) -> Result<PackedValue> {
    validate_non_empty(prefix, molten_preserves_core::view::FieldLabel("catalog short id prefix"))?;
    if let Some(full_ref) = outcome.full_ref.as_deref() {
        validate_ref(full_ref, molten_preserves_core::view::FieldLabel("catalog short id full ref"))?;
    }
    validate_refs(candidates, "catalog short id candidate ref")?;
    validate_decision(outcome.decision, molten_preserves_core::view::FieldLabel("catalog"))?;
    debug_assert!(!prefix.is_empty());
    debug_assert!(!outcome.decision.is_empty());
    Ok(record("short-id-resolution-v1", vec![
        string(CATALOG_SHORT_ID_SCHEMA),
        record("prefix", vec![string(prefix)]),
        record("full-ref", vec![optional_ref_value(outcome.full_ref.as_deref())]),
        record("candidates", vec![refs_sequence(candidates)]),
        record("candidate-count", vec![u64_value(usize_to_u64(
            candidates.len(),
            "catalog short id candidates",
        )?)]),
        record("decision", vec![string(outcome.decision)]),
        record("diagnostics", vec![strings_value(&outcome.diagnostics)]),
        checks_value(&passing(&["short-id-ui-only", "visible-candidates-only", "ambiguity-denial"])),
    ]))
}

struct ResolutionRefs<'a> {
    query_ref: &'a str,
    result_ref: &'a str,
}

fn resolution_receipt(pair: ResolutionRefs<'_>, candidates: &[String], outcome: &Outcome) -> Result<PackedValue> {
    let label = "catalog short-id refs";
    let mut refs = Vec::new();
    molten_preserves_core::bounded::extend(&mut refs, candidates, MAX_CATALOG_REFS, label)?;
    molten_preserves_core::bounded::push(&mut refs, pair.query_ref.to_string(), MAX_CATALOG_REFS, label)?;
    molten_preserves_core::bounded::push(&mut refs, pair.result_ref.to_string(), MAX_CATALOG_REFS, label)?;
    debug_assert_eq!(refs.len(), candidates.len().saturating_add(2));
    debug_assert!(!pair.query_ref.is_empty());
    receipt_value(&ReceiptValueInput {
        operation: "short-id",
        decision: outcome.decision,
        query_ref: pair.query_ref,
        result_ref: Some(pair.result_ref),
        refs: &refs,
        diagnostics: &outcome.diagnostics,
        checks: &[
            ("canonical-result-ref", "pass"),
            ("full-ref-expansion", if outcome.full_ref.is_some() { "pass" } else { "fail" }),
            ("no-name-identity", "pass"),
        ],
    })
}

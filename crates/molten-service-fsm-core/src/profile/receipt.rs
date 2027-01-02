//! The resolution decision and its canonical `<node-profile-config-resolution-v1 ...>` receipt.

use molten_preserves_core::bounded::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct FinishResolutionInput<'a> {
    pub(super) identity_ref: &'a str,
    pub(super) profile_ref: &'a str,
    pub(super) tier: &'a str,
    pub(super) schema_id: &'a str,
    pub(super) schema_version: &'a str,
    pub(super) source_language: &'a str,
    pub(super) profile_identity: &'a str,
    pub(super) accepted_overrides: Vec<String>,
    pub(super) diagnostics: Vec<String>,
    pub(super) config_value: PackedValue,
    pub(super) caveats: Vec<String>,
}

pub(super) fn finish_resolution(input: FinishResolutionInput<'_>) -> Result<Resolved> {
    let FinishResolutionInput {
        identity_ref,
        profile_ref,
        tier,
        schema_id,
        schema_version,
        source_language,
        profile_identity,
        accepted_overrides,
        mut diagnostics,
        config_value,
        caveats,
    } = input;
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    let config_ref = canonical_hash(&config_value);
    let decision = if diagnostics.iter().any(|diagnostic| is_denial(diagnostic)) {
        DECISION_DENY
    } else {
        DECISION_PASS
    };
    let resolution_value = resolution_value(ResolutionValueInput {
        decision,
        identity_ref,
        profile_ref,
        config_ref: &config_ref,
        tier,
        schema_id,
        schema_version,
        source_language,
        profile_identity,
        accepted_overrides: &accepted_overrides,
        diagnostics: &diagnostics,
        caveats: &caveats,
    })?;
    let resolution_ref = canonical_hash(&resolution_value);
    let profile_metadata_refs = vec![profile_ref.to_string(), resolution_ref.clone()];
    debug_assert!(!config_ref.is_empty());
    debug_assert!(!resolution_ref.is_empty());
    Ok(Resolved {
        decision: decision.to_string(),
        diagnostics,
        accepted_overrides,
        profile_metadata_refs,
        config_ref,
        config_value,
        resolution_ref,
        resolution_value,
    })
}

/// Whether a diagnostic denies the resolution rather than only describing it.
fn is_denial(diagnostic: &str) -> bool {
    diagnostic.starts_with("denied")
        || ["mismatch", "unsupported", "missing-required", "runtime-nickel"]
            .iter()
            .any(|marker| diagnostic.contains(marker))
}

struct ResolutionValueInput<'a> {
    decision: &'a str,
    identity_ref: &'a str,
    profile_ref: &'a str,
    config_ref: &'a str,
    tier: &'a str,
    schema_id: &'a str,
    schema_version: &'a str,
    source_language: &'a str,
    profile_identity: &'a str,
    accepted_overrides: &'a [String],
    diagnostics: &'a [String],
    caveats: &'a [String],
}

fn resolution_value(input: ResolutionValueInput<'_>) -> Result<PackedValue> {
    let mut caveats = input.caveats.to_vec();
    caveats.push(EVIDENCE_ONLY_CAVEAT.to_string());
    debug_assert!(matches!(input.decision, DECISION_PASS | DECISION_DENY));
    debug_assert!(!caveats.is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("node-profile-config-resolution-v1", vec![
        string(PROFILE_RESOLUTION_SCHEMA),
        field_string(label("decision"), input.decision),
        field_string(label("identity"), input.identity_ref),
        field_string(label("profile"), input.profile_ref),
        field_string(label("node-config"), input.config_ref),
        record("metadata", vec![
            field_string(label("tier"), input.tier),
            field_string(label("schema-id"), input.schema_id),
            field_string(label("schema-version"), input.schema_version),
            field_string(label("source-language"), input.source_language),
            field_string(label("profile-identity"), input.profile_identity),
        ]),
        field_sequence("accepted-overrides", string_values(input.accepted_overrides)?),
        field_sequence("diagnostics", string_values(input.diagnostics)?),
        field_sequence("caveats", string_values(&caveats)?),
    ]))
}

fn field_string(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

fn field_sequence(label: &str, values: Vec<PackedValue>) -> PackedValue {
    record(label, vec![sequence(values)])
}

fn string_values(values: &[String]) -> Result<Vec<PackedValue>> {
    ensure_diagnostic_bound(values.len())?;
    Ok(values.iter().map(string).collect())
}

fn ensure_diagnostic_bound(count: usize) -> Result<()> {
    Ok(ensure_count_at_most(count, MAX_DIAGNOSTICS, "node profile diagnostics")?)
}

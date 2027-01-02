//! Deterministic replay verify and first-divergence labels, and the replay probe that also
//! dispatches rollups and indexes.

use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::inventory::fields::*;
use crate::inventory::tagging::tally::*;
use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const VERIFY_LABEL: &str = "deterministic-replay-verify-v1";

/// The `(field, label)` pairs of a fixture replay verification, from field 2 on.
const FIXTURE_REFS: [(&str, &str); 8] = [
    ("expected-identity-ref", "replay-expected-identity"),
    ("actual-identity-ref", "replay-actual-identity"),
    ("expected-effect-log-ref", "replay-expected-effect-log"),
    ("actual-effect-log-ref", "replay-actual-effect-log"),
    ("expected-output-ref", "replay-expected-output"),
    ("actual-output-ref", "replay-actual-output"),
    ("expected-final-state-ref", "replay-expected-final-state"),
    ("actual-final-state-ref", "replay-actual-final-state"),
];

/// Replay verifications (gate and fixture forms), first divergences, rollups, and indexes.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn replay_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields(VERIFY_LABEL, 7) {
        return gate_verify_labels(fields).map(Some);
    }
    if let Some(fields) = value.symbol_record_fields(VERIFY_LABEL, 13) {
        return fixture_verify_labels(fields).map(Some);
    }
    if let Some(fields) = value.symbol_record_fields("deterministic-first-divergence-v1", 9) {
        return divergence_labels(fields).map(Some);
    }
    if let Some(labels) = rollup_labels(value)? {
        return Ok(Some(labels));
    }
    index_labels(value)
}

/// The first labels of a replay verification, naming its decision.
fn verify_head(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    require_schema(
        &fields[0],
        DETERMINISTIC_REPLAY_VERIFY_SCHEMA,
        molten_preserves_core::view::FieldLabel("deterministic replay verify"),
    )?;
    let decision = required_string(&fields[1], "deterministic replay decision")?;
    let labels = vec![
        "deterministic-replay:verify".to_string(),
        format!("replay-decision:{decision}"),
        format!("receipt-decision:{decision}"),
    ];
    Ok(labels)
}

fn gate_verify_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    let mut labels = verify_head(fields)?;
    let expected_report_ref = record_string(&fields[2], "expected-report-ref")?;
    let actual_report_ref = record_string(&fields[3], "actual-report-ref")?;
    let final_state_ref = record_string(&fields[4], "final-state-ref")?;
    let divergence = record_string(&fields[5], "divergence")?;
    labels.push(format!("replay-divergence:{divergence}"));
    labels.push(format!("replay-expected-report:{expected_report_ref}"));
    labels.push(format!("replay-actual-report:{actual_report_ref}"));
    labels.push(format!("replay-final-state:{final_state_ref}"));
    Ok(labels)
}

fn fixture_verify_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    let mut labels = verify_head(fields)?;
    let mut refs = Vec::with_capacity(FIXTURE_REFS.len());
    for (index, (field, label)) in FIXTURE_REFS.iter().enumerate() {
        refs.push(format!("{label}:{}", record_string(&fields[index.saturating_add(2)], field)?));
    }
    let divergence = record_string(&fields[10], "divergence")?;
    labels.push(format!("replay-divergence:{divergence}"));
    labels.extend(refs);
    Ok(labels)
}

fn divergence_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    require_schema(
        &fields[0],
        DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA,
        molten_preserves_core::view::FieldLabel("deterministic first divergence"),
    )?;
    let kind = record_string(&fields[1], "kind")?;
    let actor_id = record_string(&fields[3], "actor-id")?;
    let handler_profile_ref = record_string(&fields[5], "handler-profile-ref")?;
    let expected_ref = record_string(&fields[6], "expected-ref")?;
    let actual_ref = record_string(&fields[7], "actual-ref")?;
    let labels = vec![
        "deterministic-replay:first-divergence".to_string(),
        format!("replay-divergence:{kind}"),
        format!("replay-actor:{actor_id}"),
        format!("replay-handler-profile:{handler_profile_ref}"),
        format!("replay-expected-ref:{expected_ref}"),
        format!("replay-actual-ref:{actual_ref}"),
    ];
    debug_assert_eq!(fields.len(), 9);
    debug_assert_eq!(labels.len(), 6);
    Ok(labels)
}

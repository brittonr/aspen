//! Private bundle profiles: the encrypted refs, reveal receipts, and redaction transform a private
//! bundle export is bound to, and whether that redaction preserves gate evidence.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const GATE_PRESERVING_CHECKS: [&str; 4] = [
    "encrypted-ref-validation",
    "reveal-receipts-bound",
    "redaction-transform-bound",
    "gate-preserving-redaction",
];
const DIAGNOSTIC_ONLY_CHECKS: [&str; 4] = [
    "encrypted-ref-validation",
    "reveal-receipts-bound",
    "redaction-transform-bound",
    "diagnostic-only",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateBundleProfileInput {
    pub profile_ref: String,
    pub encrypted_refs: Vec<String>,
    pub reveal_receipt_refs: Vec<String>,
    pub transform_receipt_ref: String,
    pub is_gate_preserving: bool,
}

/// A parsed profile. `profile_ref` is the profile the bundle names, not the identity of `value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateBundleProfile {
    pub profile_ref: String,
    pub encrypted_refs: Vec<String>,
    pub reveal_receipt_refs: Vec<String>,
    pub transform_receipt_ref: String,
    pub is_gate_preserving: bool,
    pub value: PackedValue,
}

fn profile_checks(is_gate_preserving: bool) -> [&'static str; 4] {
    if is_gate_preserving {
        GATE_PRESERVING_CHECKS
    } else {
        DIAGNOSTIC_ONLY_CHECKS
    }
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn private_bundle_profile_value(input: &PrivateBundleProfileInput) -> Result<PackedValue> {
    validate_ref(&input.profile_ref, molten_preserves_core::view::FieldLabel("private bundle profile ref"))?;
    validate_refs(&input.encrypted_refs, "private bundle encrypted ref")?;
    validate_refs(&input.reveal_receipt_refs, "private bundle reveal receipt")?;
    validate_ref(
        &input.transform_receipt_ref,
        molten_preserves_core::view::FieldLabel("private bundle transform receipt"),
    )?;
    let checks = profile_checks(input.is_gate_preserving);
    Ok(record("private-bundle-profile-v1", vec![
        string(PRIVATE_BUNDLE_PROFILE_SCHEMA),
        record("profile", vec![string(&input.profile_ref)]),
        record("encrypted-refs", vec![refs_sequence(&input.encrypted_refs)]),
        record("reveal-receipts", vec![refs_sequence(&input.reveal_receipt_refs)]),
        record("transform-receipt", vec![string(&input.transform_receipt_ref)]),
        record("gate-preserving", vec![bool_value(BooleanAtom::from(input.is_gate_preserving))]),
        checks_value(&checks.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_private_bundle_profile(value: &PackedValue) -> Result<PrivateBundleProfile> {
    let fields = fields_of(value, "private-bundle-profile-v1", 7)?;
    require_schema(
        &fields[0],
        PRIVATE_BUNDLE_PROFILE_SCHEMA,
        molten_preserves_core::view::FieldLabel("private bundle profile"),
    )?;
    let profile_ref =
        read_ref(&fields[1], "profile", molten_preserves_core::view::FieldLabel("private bundle profile ref"))?;
    let encrypted_refs = read_refs(
        &fields[2],
        "encrypted-refs",
        molten_preserves_core::view::FieldLabel("private bundle encrypted refs"),
    )?;
    let reveal_receipt_refs = read_refs(
        &fields[3],
        "reveal-receipts",
        molten_preserves_core::view::FieldLabel("private bundle reveal receipts"),
    )?;
    let transform_receipt_ref = read_ref(
        &fields[4],
        "transform-receipt",
        molten_preserves_core::view::FieldLabel("private bundle transform receipt"),
    )?;
    let is_gate_preserving = read_bool(
        &fields[5],
        "gate-preserving",
        molten_preserves_core::view::FieldLabel("private bundle gate preserving"),
    )?;
    require_checks(&fields[6], &profile_checks(is_gate_preserving))?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert!(!profile_ref.is_empty());
    Ok(PrivateBundleProfile {
        profile_ref,
        encrypted_refs,
        reveal_receipt_refs,
        transform_receipt_ref,
        is_gate_preserving,
        value: value.clone(),
    })
}

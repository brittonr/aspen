//! Secret cleanup: admitted only with authority, policy, and a passing private-secret retention
//! receipt whose tombstone is the one the cleanup names.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::lexicon::*;
use crate::vault::rules::*;

const PASS_CHECKS: [&str; 4] = [
    "revocation-bound",
    "tombstone-bound",
    "retention-gc-bound",
    "idempotent-cleanup",
];
const DENY_CHECKS: [&str; 4] = [
    "cleanup-denied",
    "no-plaintext-default",
    "audit-receipt",
    "retention-preserved",
];
const DIAGNOSTICS_LABEL: &str = "secret cleanup diagnostics";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretCleanupInput {
    pub secret_ref: String,
    pub revocation_ref: String,
    pub tombstone_ref: String,
    pub retention_refs: Vec<String>,
    pub retention_receipts: Vec<PackedValue>,
    pub retention_tombstones: Vec<PackedValue>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretCleanupReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub secret_ref: String,
    pub revocation_ref: String,
    pub tombstone_ref: String,
    pub retention_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

type RefSet = alloc::collections::BTreeSet<String>;
type Receipt = molten_retention_core::holds::verdict::Receipt;

/// What the supplied retention evidence shows about the secret.
struct RetentionEvidence {
    actual_refs: RefSet,
    matching_pass_refs: RefSet,
    tombstone_receipt_refs: RefSet,
}

fn validate_input(input: &SecretCleanupInput) -> Result<()> {
    validate_ref(&input.secret_ref, molten_preserves_core::view::FieldLabel("cleanup secret ref"))?;
    validate_ref(&input.revocation_ref, molten_preserves_core::view::FieldLabel("cleanup revocation ref"))?;
    validate_ref(&input.tombstone_ref, molten_preserves_core::view::FieldLabel("cleanup tombstone ref"))?;
    validate_refs(&input.retention_refs, "cleanup retention ref")?;
    validate_refs(&input.authority_refs, "cleanup authority ref")?;
    validate_refs(&input.policy_refs, "cleanup policy ref")?;
    let receipts = input.retention_receipts.len();
    molten_preserves_core::bounded::ensure_count_at_most(receipts, MAX_SECRET_REFS, "cleanup retention receipts")?;
    let tombstones = input.retention_tombstones.len();
    molten_preserves_core::bounded::ensure_count_at_most(tombstones, MAX_SECRET_REFS, "cleanup retention tombstones")?;
    Ok(())
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_secret_cleanup_admission(input: &SecretCleanupInput) -> Result<SecretStateDecision> {
    validate_input(input)?;
    let mut diagnostics = retention_diagnostics(input)?;
    if input.authority_refs.is_empty() {
        diagnostics.push("secret cleanup requires authority evidence".to_string());
    }
    if input.policy_refs.is_empty() {
        diagnostics.push("secret cleanup requires policy evidence".to_string());
    }
    let diagnostics = bounded_diagnostics(diagnostics, DIAGNOSTICS_LABEL)?;
    Ok(settle(diagnostics, SettlementGrants {
        is_cleanup_requested: true,
        ..SettlementGrants::default()
    }))
}

fn is_cleanup_pass(receipt: &Receipt, secret_ref: &str) -> bool {
    let is_cleanup_action = matches!(
        receipt.action.as_str(),
        molten_retention_core::vocab::ACTION_DELETE
            | molten_retention_core::vocab::ACTION_TOMBSTONE
            | molten_retention_core::vocab::ACTION_REDACT
    );
    receipt.decision == "pass"
        && receipt.object_ref == secret_ref
        && receipt.retention_class == molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF
        && is_cleanup_action
}

fn retention_evidence(input: &SecretCleanupInput) -> Result<(RetentionEvidence, Vec<String>)> {
    let mut evidence = RetentionEvidence {
        actual_refs: RefSet::new(),
        matching_pass_refs: RefSet::new(),
        tombstone_receipt_refs: RefSet::new(),
    };
    let mut raw_diagnostics: Vec<&'static str> =
        Vec::with_capacity(input.retention_tombstones.len().saturating_add(input.retention_receipts.len()));
    for tombstone_value in &input.retention_tombstones {
        match molten_retention_core::holds::verdict::parse_tombstone(tombstone_value) {
            Ok(tombstone) if tombstone.tombstone_ref == input.tombstone_ref => {
                evidence.tombstone_receipt_refs.insert(tombstone.receipt_ref);
            }
            Ok(_) => {}
            Err(_) => raw_diagnostics.push("secret cleanup retention tombstone invalid"),
        }
    }
    for receipt_value in &input.retention_receipts {
        let Ok(receipt) = molten_retention_core::holds::verdict::parse_receipt(receipt_value) else {
            raw_diagnostics.push("secret cleanup retention receipt invalid");
            continue;
        };
        if is_cleanup_pass(&receipt, &input.secret_ref) {
            evidence.matching_pass_refs.insert(receipt.receipt_ref.clone());
        }
        evidence.actual_refs.insert(receipt.receipt_ref);
    }
    let diagnostics =
        bounded_diagnostics(raw_diagnostics.into_iter().map(str::to_string).collect(), DIAGNOSTICS_LABEL)?;
    debug_assert!(evidence.matching_pass_refs.len() <= evidence.actual_refs.len());
    debug_assert!(evidence.actual_refs.len() <= input.retention_receipts.len());
    Ok((evidence, diagnostics))
}

fn retention_diagnostics(input: &SecretCleanupInput) -> Result<Vec<String>> {
    let (evidence, mut diagnostics) = retention_evidence(input)?;
    let expected_refs = input.retention_refs.iter().cloned().collect::<RefSet>();
    let has_matching_tombstone = evidence
        .matching_pass_refs
        .iter()
        .any(|receipt_ref| evidence.tombstone_receipt_refs.contains(receipt_ref));
    if input.retention_receipts.is_empty() {
        diagnostics.push("secret cleanup requires retention receipt evidence".to_string());
    }
    if expected_refs != evidence.actual_refs {
        diagnostics.push("secret cleanup retention receipt refs mismatch".to_string());
    }
    if evidence.matching_pass_refs.is_empty() {
        diagnostics.push("secret cleanup requires passing private-secret retention receipt".to_string());
    } else if !has_matching_tombstone {
        diagnostics.push("secret cleanup retention tombstone mismatch".to_string());
    }
    debug_assert!(has_matching_tombstone || !diagnostics.is_empty());
    debug_assert!(!input.retention_receipts.is_empty() || !diagnostics.is_empty());
    bounded_diagnostics(diagnostics, DIAGNOSTICS_LABEL)
}

pub fn secret_cleanup_receipt_value(input: &SecretCleanupInput) -> Result<PackedValue> {
    let cleanup_decision = evaluate_secret_cleanup_admission(input)?;
    let decision = cleanup_decision.decision.as_str();
    let checks = if decision == "pass" { PASS_CHECKS } else { DENY_CHECKS };
    Ok(record("secret-cleanup-receipt-v1", vec![
        string(SECRET_CLEANUP_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("secret", vec![string(&input.secret_ref)]),
        record("revocation", vec![string(&input.revocation_ref)]),
        record("tombstone", vec![string(&input.tombstone_ref)]),
        record("retention", vec![refs_sequence(&input.retention_refs)]),
        diagnostics_value(&cleanup_decision.diagnostics),
        checks_value(&checks.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_secret_cleanup_receipt(value: &PackedValue) -> Result<SecretCleanupReceipt> {
    let fields = fields_of(value, "secret-cleanup-receipt-v1", 8)?;
    require_schema(
        &fields[0],
        SECRET_CLEANUP_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("secret cleanup"),
    )?;
    let decision = read_decision(&fields[1])?;
    let secret_ref = read_ref(&fields[2], "secret", molten_preserves_core::view::FieldLabel("cleanup secret"))?;
    let revocation_ref =
        read_ref(&fields[3], "revocation", molten_preserves_core::view::FieldLabel("cleanup revocation"))?;
    let tombstone_ref =
        read_ref(&fields[4], "tombstone", molten_preserves_core::view::FieldLabel("cleanup tombstone"))?;
    let retention_refs =
        read_refs(&fields[5], "retention", molten_preserves_core::view::FieldLabel("cleanup retention"))?;
    let diagnostics = read_diagnostics(&fields[6])?;
    require_checks(&fields[7], if decision == "pass" { &PASS_CHECKS } else { &DENY_CHECKS })?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!decision.is_empty());
    Ok(SecretCleanupReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        secret_ref,
        revocation_ref,
        tombstone_ref,
        retention_refs,
        diagnostics,
        value: value.clone(),
    })
}

//! UCAN verification facts, their check table, and the denial diagnostics they produce.

use molten_preserves_core::model::*;

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub type UcanCheckEvaluator = fn(&UcanVerificationChecks) -> bool;
pub type UcanCheckSpec = (&'static str, UcanCheckEvaluator);

/// Every UCAN check in receipt order, with the fact that passes it.
pub const UCAN_CHECKS: &[UcanCheckSpec] = &[
    ("signature-valid", |checks| checks.signature_valid),
    ("holder-bound", |checks| checks.holder_matches),
    ("audience-bound", |checks| checks.audience_matches),
    ("session-bound", |checks| checks.session_matches),
    ("context-bound", |checks| checks.context_matches),
    ("time-window-valid", |checks| checks.time_valid),
    ("proof-chain-present", |checks| checks.proofs_present),
    ("revocation-clean", |checks| checks.revocation_clean),
    ("caveats-satisfied", |checks| checks.caveats_satisfied),
    ("replay-fresh", |checks| checks.replay_fresh),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UcanVerificationChecks {
    pub signature_valid: bool,
    pub holder_matches: bool,
    pub audience_matches: bool,
    pub session_matches: bool,
    pub context_matches: bool,
    pub time_valid: bool,
    pub proofs_present: bool,
    pub revocation_clean: bool,
    pub caveats_satisfied: bool,
    pub replay_fresh: bool,
}

impl UcanVerificationChecks {
    pub fn all_pass() -> Self {
        Self {
            signature_valid: true,
            holder_matches: true,
            audience_matches: true,
            session_matches: true,
            context_matches: true,
            time_valid: true,
            proofs_present: true,
            revocation_clean: true,
            caveats_satisfied: true,
            replay_fresh: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UcanVerificationInput {
    pub compact_token_ref: String,
    pub proofset_ref: String,
    pub proof_refs: Vec<String>,
    pub verification_key_refs: Vec<String>,
    pub caveat_decision_refs: Vec<String>,
    pub revocation_fact_refs: Vec<String>,
    pub replay_fact_refs: Vec<String>,
    pub derived_grant_refs: Vec<String>,
    pub request_ref: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub resource_ref: String,
    pub ability: String,
    pub scope: String,
    pub checks: UcanVerificationChecks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UcanVerificationReceipt<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub compact_token_ref: String,
    pub proofset_ref: String,
    pub proof_refs: Vec<String>,
    pub verification_key_refs: Vec<String>,
    pub caveat_decision_refs: Vec<String>,
    pub revocation_fact_refs: Vec<String>,
    pub replay_fact_refs: Vec<String>,
    pub derived_grant_refs: Vec<String>,
    pub request_ref: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub resource_ref: String,
    pub ability: String,
    pub scope: String,
    pub value: V,
    pub receipt_ref: String,
}

value_carrier!(UcanVerificationReceipt {
    decision,
    diagnostics,
    compact_token_ref,
    proofset_ref,
    proof_refs,
    verification_key_refs,
    caveat_decision_refs,
    revocation_fact_refs,
    replay_fact_refs,
    derived_grant_refs,
    request_ref,
    holder_ref,
    session_ref,
    context_ref,
    resource_ref,
    ability,
    scope,
    receipt_ref,
});

/// Checks that every reference in a UCAN verification input is canonical.
pub fn validate_ucan_verification_input(input: &UcanVerificationInput) -> Result<()> {
    let single = [
        &input.compact_token_ref,
        &input.proofset_ref,
        &input.request_ref,
        &input.holder_ref,
        &input.session_ref,
        &input.context_ref,
        &input.resource_ref,
    ];
    let lists = [
        &input.proof_refs,
        &input.verification_key_refs,
        &input.caveat_decision_refs,
        &input.revocation_fact_refs,
        &input.replay_fact_refs,
        &input.derived_grant_refs,
    ];
    let refs = single.into_iter().chain(lists.into_iter().flatten());
    crate::denial::check_refs(refs.map(String::as_str), RefContext::Bare)?;
    debug_assert_eq!(single.len(), 7);
    debug_assert_eq!(lists.len(), 6);
    Ok(())
}

/// The failed checks in table order, then the missing proof, key, and derived-grant evidence.
pub fn ucan_verification_diagnostics(input: &UcanVerificationInput) -> Vec<String> {
    let failed_checks = UCAN_CHECKS
        .iter()
        .filter(|(_, predicate)| !predicate(&input.checks))
        .map(|(name, _)| format!("UCAN {name} check failed"));
    let missing_evidence = [
        (input.proof_refs.is_empty(), "UCAN proof refs are required"),
        (input.verification_key_refs.is_empty(), "UCAN verification key evidence is required"),
        (input.derived_grant_refs.is_empty(), "UCAN derived grant refs are required"),
    ]
    .into_iter()
    .filter(|(is_missing, _)| *is_missing)
    .map(|(_, diagnostic)| String::from(diagnostic));
    failed_checks.chain(missing_evidence).collect()
}

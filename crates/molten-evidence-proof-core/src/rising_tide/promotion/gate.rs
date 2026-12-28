//! Verdict types and top-level fail-closed world promotion gate evaluation.

use super::slots::apply_promotion_slots;
use super::slots::select_latest_promotion_slots;
use crate::rising_tide::HardwareBreakGlass;
use crate::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA;
use crate::rising_tide::RejectedReceipt;
use crate::rising_tide::RisingTideError;
use crate::rising_tide::RisingTideProvenanceClass;
use crate::rising_tide::RisingTideReceipt;
use crate::rising_tide::crypto::dedup_classes;
use crate::rising_tide::crypto::validate_blake3_hex;

/// Final outcome of the Rising-Tide world promotion gate.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum PromotionDecision {
    Allow,
    AllowWithBreakGlass,
    Deny,
}

/// Fail-closed verdict returned by `evaluate_world_promotion`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RisingTidePromotionVerdict {
    pub schema: alloc::string::String,
    pub allowed: bool,
    pub decision: PromotionDecision,
    pub candidate_generation_blake3: alloc::string::String,
    pub evaluated_at_unix_secs: u64,
    pub required_classes: alloc::vec::Vec<RisingTideProvenanceClass>,
    pub satisfied_classes:
        alloc::collections::BTreeMap<RisingTideProvenanceClass, alloc::vec::Vec<alloc::string::String>>,
    pub missing_classes: alloc::vec::Vec<RisingTideProvenanceClass>,
    pub uncovered_repos: alloc::vec::Vec<alloc::string::String>,
    pub rejected_receipts: alloc::vec::Vec<RejectedReceipt>,
    pub reasons: alloc::vec::Vec<alloc::string::String>,
    pub break_glass_used: bool,
    pub break_glass_approver_kind: Option<alloc::string::String>,
    pub break_glass_non_claims: alloc::vec::Vec<alloc::string::String>,
}

/// Fail-closed evaluation of whether a candidate world generation may be promoted.
///
/// Rejects:
/// - empty `trusted_pubkeys` (fail-closed: operator-pinned trust roots are mandatory)
/// - malformed `candidate_gen` or empty `required_classes`
/// - missing required provenance classes
/// - provenance substitution attempts (e.g., `LoopbackUnit` or `CassetteReplay` for VM/physical)
/// - stale receipts (`generation_blake3` mismatch, `git_rev` mismatch, or TTL expiry)
/// - empty `non_claims`
/// - `status != Verified` (including `Failed` and `NotApplicable`)
/// - invalid or untrusted Ed25519 signatures
///
/// Permits `hardware_break_glass` ONLY with a valid Ed25519 signature from `trusted_pubkeys`,
/// matching candidate generation, non-empty `non_claims`, unexpired window, and allowed hardware
/// `approver_kind`.
pub fn evaluate_world_promotion(
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &[RisingTideProvenanceClass],
    receipts: &[RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<HardwareBreakGlass>,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    evaluate_world_promotion_with_trusted_keys(
        candidate_gen,
        expected_repo_revs,
        required_classes,
        receipts,
        now_unix_secs,
        hardware_break_glass,
        trusted_pubkeys,
    )
}

/// Same fail-closed promotion gate as [`evaluate_world_promotion`], requiring a non-empty
/// `trusted_pubkeys` trust-root set.
pub fn evaluate_world_promotion_with_trusted_keys(
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &[RisingTideProvenanceClass],
    receipts: &[RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<HardwareBreakGlass>,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    let dedup_required = dedup_classes(required_classes);
    let mut verdict = RisingTidePromotionVerdict {
        schema: alloc::string::String::from(RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
        allowed: false,
        decision: PromotionDecision::Deny,
        candidate_generation_blake3: alloc::string::String::from(candidate_gen),
        evaluated_at_unix_secs: now_unix_secs,
        required_classes: dedup_required.clone(),
        satisfied_classes: alloc::collections::BTreeMap::new(),
        missing_classes: dedup_required.clone(),
        uncovered_repos: expected_repo_revs.keys().cloned().collect(),
        rejected_receipts: alloc::vec::Vec::new(),
        reasons: alloc::vec::Vec::new(),
        break_glass_used: false,
        break_glass_approver_kind: None,
        break_glass_non_claims: alloc::vec::Vec::new(),
    };

    if trusted_pubkeys.is_empty() {
        verdict.reasons.push(alloc::format!("{}", RisingTideError::EmptyTrustedKeyset));
        return verdict;
    }

    if let Err(error) = validate_blake3_hex(candidate_gen, "candidate_gen") {
        verdict.reasons.push(alloc::format!("{error}"));
        return verdict;
    }
    if dedup_required.is_empty() {
        verdict.reasons.push(alloc::string::String::from("no required provenance classes specified"));
        return verdict;
    }

    let (latest_by_slot, initial_rejected) =
        select_latest_promotion_slots(receipts, candidate_gen, expected_repo_revs, now_unix_secs, trusted_pubkeys);
    verdict.rejected_receipts.extend(initial_rejected);

    let applied = apply_promotion_slots(&latest_by_slot, &dedup_required);
    let covered_repos = applied.covered_repos;
    let failed_required_classes = applied.failed_required_classes;
    verdict.satisfied_classes = applied.satisfied_classes;
    verdict.rejected_receipts.extend(applied.rejected_receipts);

    for failed_class in &failed_required_classes {
        verdict.satisfied_classes.remove(failed_class);
    }

    for refs in verdict.satisfied_classes.values_mut() {
        refs.sort();
    }

    verdict.missing_classes = dedup_required
        .iter()
        .copied()
        .filter(|class| !verdict.satisfied_classes.contains_key(class))
        .collect();

    verdict.uncovered_repos =
        expected_repo_revs.keys().filter(|repo| !covered_repos.contains(*repo)).cloned().collect();

    if verdict.missing_classes.is_empty() && verdict.uncovered_repos.is_empty() && failed_required_classes.is_empty() {
        verdict.allowed = true;
        verdict.decision = PromotionDecision::Allow;
        verdict
            .reasons
            .push(alloc::string::String::from("all required provenance classes and expected repo revisions verified"));
        return verdict;
    }

    for failed_class in &failed_required_classes {
        verdict.reasons.push(alloc::format!(
            "required provenance class `{}` has an active failed latest receipt",
            failed_class.as_str()
        ));
    }
    for missing in &verdict.missing_classes {
        verdict.reasons.push(alloc::format!("missing verified provenance class `{}`", missing.as_str()));
    }
    for repo in &verdict.uncovered_repos {
        verdict
            .reasons
            .push(alloc::format!("expected repo `{repo}` has no verified fresh receipt matching required classes"));
    }

    if let Some(break_glass) = hardware_break_glass {
        match break_glass.verify(candidate_gen, now_unix_secs, trusted_pubkeys) {
            Ok(_) => {
                verdict.allowed = true;
                verdict.decision = PromotionDecision::AllowWithBreakGlass;
                verdict.break_glass_used = true;
                verdict.break_glass_approver_kind = Some(break_glass.approver_kind);
                verdict.break_glass_non_claims = break_glass.non_claims;
                verdict.reasons.push(alloc::format!(
                    "allowed via verified hardware break-glass ({})",
                    verdict.break_glass_approver_kind.as_deref().unwrap_or("unknown")
                ));
            }
            Err(error) => {
                verdict.reasons.push(alloc::format!("hardware break-glass rejected: {error}"));
            }
        }
    }

    verdict
}

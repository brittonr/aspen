//! Verdict types and top-level fail-closed world promotion gate evaluation.

use super::slots::MAX_PROMOTION_SLOTS;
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

struct PromotionEvalInput<'a> {
    candidate_gen: &'a str,
    expected_repo_revs: &'a alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &'a [RisingTideProvenanceClass],
    receipts: &'a [RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<HardwareBreakGlass>,
    trusted_pubkeys: &'a [ed25519_dalek::VerifyingKey],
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
    evaluate_world_promotion_with_slot_limit(
        PromotionEvalInput {
            candidate_gen,
            expected_repo_revs,
            required_classes,
            receipts,
            now_unix_secs,
            hardware_break_glass,
            trusted_pubkeys,
        },
        MAX_PROMOTION_SLOTS,
    )
}

fn evaluate_world_promotion_with_slot_limit(
    input: PromotionEvalInput<'_>,
    max_slots: usize,
) -> RisingTidePromotionVerdict {
    let PromotionEvalInput {
        candidate_gen,
        expected_repo_revs,
        required_classes,
        receipts,
        now_unix_secs,
        hardware_break_glass,
        trusted_pubkeys,
    } = input;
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

    let (latest_by_slot, initial_rejected, slot_limit_exceeded) = select_latest_promotion_slots(
        receipts,
        candidate_gen,
        expected_repo_revs,
        now_unix_secs,
        trusted_pubkeys,
        max_slots,
    );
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

    if !slot_limit_exceeded
        && verdict.missing_classes.is_empty()
        && verdict.uncovered_repos.is_empty()
        && failed_required_classes.is_empty()
    {
        verdict.allowed = true;
        verdict.decision = PromotionDecision::Allow;
        verdict
            .reasons
            .push(alloc::string::String::from("all required provenance classes and expected repo revisions verified"));
        return verdict;
    }

    if slot_limit_exceeded {
        verdict.reasons.push(alloc::format!(
            "promotion slot capacity exceeded ({max_slots}); failing closed instead of dropping receipts"
        ));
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

#[cfg(test)]
mod slot_bound_tests {
    use super::*;
    use crate::rising_tide::RISING_TIDE_RECEIPT_SCHEMA;
    use crate::rising_tide::ReceiptRejectionReason;
    use crate::rising_tide::RisingTideStatus;

    fn signed_receipt(
        host: &str,
        status: RisingTideStatus,
        gen_hex: &str,
        signing_key: &ed25519_dalek::SigningKey,
    ) -> Result<RisingTideReceipt, RisingTideError> {
        let mut receipt = RisingTideReceipt {
            schema: alloc::string::String::from(RISING_TIDE_RECEIPT_SCHEMA),
            repo: alloc::string::String::from("Aspen"),
            git_rev: alloc::string::String::from("rev-1"),
            host: alloc::string::String::from(host),
            arch: alloc::string::String::from("x86_64-linux"),
            generation_blake3: alloc::string::String::from(gen_hex),
            provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
            status,
            recorded_at_unix_secs: 1_000,
            ttl_secs: 3_600,
            fabric_logical_tick: 1,
            profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
            replay_digest_blake3: Some(alloc::string::String::from(gen_hex)),
            guest_image_closure_digest: Some(alloc::string::String::from(gen_hex)),
            non_claims: alloc::vec![alloc::string::String::from("slot bound test")],
            signer_key_id: alloc::string::String::new(),
            signature_hex: alloc::string::String::new(),
        };
        receipt.sign_with_key(signing_key)?;
        Ok(receipt)
    }

    #[test]
    fn promotion_slot_capacity_overflow_fails_closed_even_when_overflowing_receipt_is_failed() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[0x31; 32]);
        let trusted = [key.verifying_key()];
        let gen_hex = alloc::string::String::from(blake3::hash(b"slot-cap-gen").to_hex().as_str());
        let expected_revs = alloc::collections::BTreeMap::from([(
            alloc::string::String::from("Aspen"),
            alloc::string::String::from("rev-1"),
        )]);
        let receipts = [
            signed_receipt("host-a", RisingTideStatus::Verified, &gen_hex, &key).expect("sign host-a"),
            signed_receipt("host-b", RisingTideStatus::Failed, &gen_hex, &key).expect("sign host-b"),
        ];

        // With max_slots = 1, slot #2 (`host-b`, Failed) overflows the slot table; gate MUST Deny.
        let verdict = evaluate_world_promotion_with_slot_limit(
            PromotionEvalInput {
                candidate_gen: &gen_hex,
                expected_repo_revs: &expected_revs,
                required_classes: &[RisingTideProvenanceClass::DeterministicChaosControlVm],
                receipts: &receipts,
                now_unix_secs: 1_100,
                hardware_break_glass: None,
                trusted_pubkeys: &trusted,
            },
            1,
        );
        assert!(!verdict.allowed, "slot overflow must never fail open");
        assert_eq!(verdict.decision, PromotionDecision::Deny);
        assert!(
            verdict.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::SlotCapacityExceeded),
            "expected SlotCapacityExceeded in rejected_receipts: {:?}",
            verdict.rejected_receipts
        );
        assert!(
            verdict.reasons.iter().any(|r| r.contains("slot capacity exceeded")),
            "expected capacity-exceeded reason: {:?}",
            verdict.reasons
        );
    }
}

//! Verdict types and top-level fail-closed world promotion gate evaluation.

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
    pub required_classes: alloc::vec::Vec<crate::rising_tide::RisingTideProvenanceClass>,
    pub satisfied_classes: alloc::collections::BTreeMap<
        crate::rising_tide::RisingTideProvenanceClass,
        alloc::vec::Vec<alloc::string::String>,
    >,
    pub missing_classes: alloc::vec::Vec<crate::rising_tide::RisingTideProvenanceClass>,
    pub uncovered_repos: alloc::vec::Vec<alloc::string::String>,
    pub rejected_receipts: alloc::vec::Vec<crate::rising_tide::RejectedReceipt>,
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
pub fn evaluate_world_promotion(input: PromotionEvalInput<'_>) -> RisingTidePromotionVerdict {
    evaluate_world_promotion_with_slot_limit(input, super::bins::MAX_PROMOTION_SLOTS)
}

/// Parameters for fail-closed world promotion evaluation via [`evaluate_world_promotion`].
pub struct PromotionEvalInput<'a> {
    pub candidate_gen: &'a str,
    pub expected_repo_revs: &'a alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    pub required_classes: &'a [crate::rising_tide::RisingTideProvenanceClass],
    pub receipts: &'a [crate::rising_tide::RisingTideReceipt],
    pub now_unix_secs: u64,
    pub hardware_break_glass: Option<crate::rising_tide::HardwareBreakGlass>,
    pub trusted_pubkeys: &'a [ed25519_dalek::VerifyingKey],
}

/// Same fail-closed promotion gate as [`evaluate_world_promotion`], requiring a non-empty
/// `trusted_pubkeys` trust-root set.
pub fn evaluate_world_promotion_with_trusted_keys(
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &[crate::rising_tide::RisingTideProvenanceClass],
    receipts: &[crate::rising_tide::RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<crate::rising_tide::HardwareBreakGlass>,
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
        super::bins::MAX_PROMOTION_SLOTS,
    )
}

fn initial_denied_verdict(
    candidate_gen: &str,
    now_unix_secs: u64,
    dedup_required: &[crate::rising_tide::RisingTideProvenanceClass],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
) -> RisingTidePromotionVerdict {
    RisingTidePromotionVerdict {
        schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
        allowed: false,
        decision: PromotionDecision::Deny,
        candidate_generation_blake3: alloc::string::String::from(candidate_gen),
        evaluated_at_unix_secs: now_unix_secs,
        required_classes: dedup_required.to_vec(),
        satisfied_classes: alloc::collections::BTreeMap::new(),
        missing_classes: dedup_required.to_vec(),
        uncovered_repos: expected_repo_revs.keys().cloned().collect(),
        rejected_receipts: alloc::vec::Vec::new(),
        reasons: alloc::vec::Vec::new(),
        break_glass_used: false,
        break_glass_approver_kind: None,
        break_glass_non_claims: alloc::vec::Vec::new(),
    }
}

fn record_denial_and_break_glass(
    mut verdict: RisingTidePromotionVerdict,
    failed_required_classes: &alloc::collections::BTreeSet<crate::rising_tide::RisingTideProvenanceClass>,
    slot_limit_exceeded: Option<usize>,
    break_glass: Option<(crate::rising_tide::HardwareBreakGlass, &[ed25519_dalek::VerifyingKey])>,
) -> RisingTidePromotionVerdict {
    if let Some(max_slots) = slot_limit_exceeded {
        verdict.reasons.push(alloc::format!(
            "promotion slot capacity exceeded ({max_slots}); failing closed instead of dropping receipts"
        ));
    }
    for failed_class in failed_required_classes {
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
    if let Some((bg, trusted_pubkeys)) = break_glass {
        match bg.verify(&verdict.candidate_generation_blake3, verdict.evaluated_at_unix_secs, trusted_pubkeys) {
            Ok(_) => {
                verdict.allowed = true;
                verdict.decision = PromotionDecision::AllowWithBreakGlass;
                verdict.break_glass_used = true;
                verdict.break_glass_approver_kind = Some(bg.approver_kind);
                verdict.break_glass_non_claims = bg.non_claims;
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

fn check_promotion_preconditions(
    candidate_gen: &str,
    dedup_required: &[crate::rising_tide::RisingTideProvenanceClass],
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> Option<alloc::string::String> {
    if trusted_pubkeys.is_empty() {
        return Some(alloc::format!("{}", crate::rising_tide::RisingTideError::EmptyTrustedKeyset));
    }
    if let Err(error) = crate::surge::crypto::validate_blake3_hex(candidate_gen, "candidate_gen") {
        return Some(alloc::format!("{error}"));
    }
    if dedup_required.is_empty() {
        return Some(alloc::string::String::from("no required provenance classes specified"));
    }
    None
}

pub(super) fn evaluate_world_promotion_with_slot_limit(
    input: PromotionEvalInput<'_>,
    max_slots: usize,
) -> RisingTidePromotionVerdict {
    let dedup_required = crate::surge::crypto::dedup_classes(input.required_classes);
    let mut verdict =
        initial_denied_verdict(input.candidate_gen, input.now_unix_secs, &dedup_required, input.expected_repo_revs);
    if let Some(reason) = check_promotion_preconditions(input.candidate_gen, &dedup_required, input.trusted_pubkeys) {
        verdict.reasons.push(reason);
        return verdict;
    }

    let (latest_by_slot, initial_rejected, slot_limit_exceeded) =
        super::bins::select_latest_promotion_slots(&super::bins::SlotSelectionInput {
            receipts: input.receipts,
            candidate_gen: input.candidate_gen,
            expected_repo_revs: input.expected_repo_revs,
            now_unix_secs: input.now_unix_secs,
            trusted_pubkeys: input.trusted_pubkeys,
            max_slots,
        });
    verdict.rejected_receipts.extend(initial_rejected);

    let applied = super::bins::apply_promotion_slots(&latest_by_slot, &dedup_required);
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
        input.expected_repo_revs.keys().filter(|repo| !covered_repos.contains(*repo)).cloned().collect();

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

    record_denial_and_break_glass(
        verdict,
        &failed_required_classes,
        slot_limit_exceeded.then_some(max_slots),
        input.hardware_break_glass.map(|bg| (bg, input.trusted_pubkeys)),
    )
}

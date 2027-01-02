//! Per-slot receipt selection, anti-substitution checking, and freshness validation for world
//! promotion.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

pub(super) type PromotionSlotMap<'a> = alloc::collections::BTreeMap<
    (&'a str, crate::rising_tide::RisingTideProvenanceClass, &'a str),
    (alloc::string::String, &'a crate::rising_tide::RisingTideReceipt),
>;

pub(super) struct AppliedSlots {
    pub(super) covered_repos: alloc::collections::BTreeSet<alloc::string::String>,
    pub(super) failed_required_classes: alloc::collections::BTreeSet<crate::rising_tide::RisingTideProvenanceClass>,
    pub(super) satisfied_classes: alloc::collections::BTreeMap<
        crate::rising_tide::RisingTideProvenanceClass,
        alloc::vec::Vec<alloc::string::String>,
    >,
    pub(super) rejected_receipts: alloc::vec::Vec<crate::rising_tide::RejectedReceipt>,
}

/// Maximum distinct `(repo, provenance_class, host)` slots retained during promotion evaluation.
pub(super) const MAX_PROMOTION_SLOTS: usize = 16_384;

pub(super) struct SlotSelectionInput<'a> {
    pub(super) receipts: &'a [crate::rising_tide::RisingTideReceipt],
    pub(super) candidate_gen: &'a str,
    pub(super) expected_repo_revs: &'a alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    pub(super) now_unix_secs: u64,
    pub(super) trusted_pubkeys: &'a [ed25519_dalek::VerifyingKey],
    pub(super) max_slots: usize,
}

pub(super) fn select_latest_promotion_slots<'a>(
    input: &SlotSelectionInput<'a>,
) -> (PromotionSlotMap<'a>, alloc::vec::Vec<crate::rising_tide::RejectedReceipt>, bool) {
    let SlotSelectionInput {
        receipts,
        candidate_gen,
        expected_repo_revs,
        now_unix_secs,
        trusted_pubkeys,
        max_slots,
    } = *input;
    let mut latest_by_slot: PromotionSlotMap<'a> = alloc::collections::BTreeMap::new();
    let mut rejected_out = alloc::vec::Vec::with_capacity(receipts.len());
    let mut is_slot_limit_exceeded = false;
    for receipt in receipts {
        match check_receipt_freshness_for_promotion(
            receipt,
            candidate_gen,
            expected_repo_revs,
            now_unix_secs,
            trusted_pubkeys,
        ) {
            Ok(receipt_id) => {
                let slot_key = (receipt.repo.as_str(), receipt.provenance_class, receipt.host.as_str());
                let candidate_order = (receipt.recorded_at_unix_secs, receipt.fabric_logical_tick, receipt_id.as_str());
                if let Some(existing_slot) = latest_by_slot.get_mut(&slot_key) {
                    let existing_order = (
                        existing_slot.1.recorded_at_unix_secs,
                        existing_slot.1.fabric_logical_tick,
                        existing_slot.0.as_str(),
                    );
                    if candidate_order > existing_order {
                        *existing_slot = (receipt_id, receipt);
                    }
                } else if latest_by_slot.len() < max_slots {
                    latest_by_slot.insert(slot_key, (receipt_id, receipt));
                } else {
                    is_slot_limit_exceeded = true;
                    rejected_out.push(crate::rising_tide::RejectedReceipt {
                        receipt_blake3: receipt_id,
                        repo: receipt.repo.clone(),
                        host: receipt.host.clone(),
                        provenance_class: receipt.provenance_class,
                        reason: crate::rising_tide::ReceiptRejectionReason::SlotCapacityExceeded,
                        detail: alloc::format!("promotion slot capacity exceeded ({max_slots}); failing closed"),
                    });
                }
            }
            Err(rejected) => rejected_out.push(rejected),
        }
    }
    debug_assert!(latest_by_slot.len() <= max_slots);
    debug_assert!(rejected_out.len() <= receipts.len());
    (latest_by_slot, rejected_out, is_slot_limit_exceeded)
}

fn reject_slot(
    receipt_id: &str,
    receipt: &crate::rising_tide::RisingTideReceipt,
    reason: crate::rising_tide::ReceiptRejectionReason,
    detail: alloc::borrow::Cow<'_, str>,
) -> crate::rising_tide::RejectedReceipt {
    crate::rising_tide::RejectedReceipt {
        receipt_blake3: alloc::string::String::from(receipt_id),
        repo: receipt.repo.clone(),
        host: receipt.host.clone(),
        provenance_class: receipt.provenance_class,
        reason,
        detail: detail.into_owned(),
    }
}

pub(super) fn apply_promotion_slots(
    latest_by_slot: &PromotionSlotMap<'_>,
    required_classes: &[crate::rising_tide::RisingTideProvenanceClass],
) -> AppliedSlots {
    let mut applied = AppliedSlots {
        covered_repos: alloc::collections::BTreeSet::new(),
        failed_required_classes: alloc::collections::BTreeSet::new(),
        satisfied_classes: alloc::collections::BTreeMap::new(),
        rejected_receipts: alloc::vec::Vec::with_capacity(latest_by_slot.len()),
    };
    for (receipt_id, receipt) in latest_by_slot.values() {
        let matched: alloc::vec::Vec<crate::rising_tide::RisingTideProvenanceClass> = required_classes
            .iter()
            .copied()
            .filter(|required| receipt.provenance_class.can_satisfy(*required))
            .collect();
        if matched.is_empty() {
            applied.rejected_receipts.push(reject_slot(
                receipt_id,
                receipt,
                crate::rising_tide::ReceiptRejectionReason::ProvenanceSubstitution,
                alloc::borrow::Cow::Owned(alloc::format!(
                    "provenance class `{}` cannot satisfy any required class",
                    receipt.provenance_class.as_str()
                )),
            ));
            continue;
        }
        match receipt.status {
            crate::rising_tide::RisingTideStatus::Verified => {
                applied.covered_repos.insert(receipt.repo.clone());
                for class in matched {
                    let entry = applied.satisfied_classes.entry(class).or_default();
                    if !entry.contains(receipt_id) {
                        entry.push(receipt_id.clone());
                    }
                }
            }
            crate::rising_tide::RisingTideStatus::Failed => {
                applied.failed_required_classes.extend(matched);
                applied.rejected_receipts.push(reject_slot(
                    receipt_id,
                    receipt,
                    crate::rising_tide::ReceiptRejectionReason::StatusNotVerified,
                    alloc::borrow::Cow::Owned(alloc::format!(
                        "latest receipt for ({}, {}, {}) has status `failed`; blocks promotion",
                        receipt.repo,
                        receipt.provenance_class.as_str(),
                        receipt.host
                    )),
                ));
            }
            crate::rising_tide::RisingTideStatus::NotApplicable => {
                applied.rejected_receipts.push(reject_slot(
                    receipt_id,
                    receipt,
                    crate::rising_tide::ReceiptRejectionReason::StatusNotVerified,
                    alloc::borrow::Cow::Borrowed(
                        "receipt status is `not_applicable`; only `verified` satisfies world promotion",
                    ),
                ));
            }
        }
    }
    debug_assert!(applied.covered_repos.len() <= latest_by_slot.len());
    debug_assert!(applied.rejected_receipts.len() <= latest_by_slot.len());
    applied
}

fn check_receipt_freshness_for_promotion(
    receipt: &crate::rising_tide::RisingTideReceipt,
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> Result<alloc::string::String, crate::rising_tide::RejectedReceipt> {
    let receipt_id = receipt.receipt_blake3();
    let reject = |reason: crate::rising_tide::ReceiptRejectionReason, detail: alloc::string::String| {
        crate::rising_tide::RejectedReceipt {
            receipt_blake3: receipt_id.clone(),
            repo: receipt.repo.clone(),
            host: receipt.host.clone(),
            provenance_class: receipt.provenance_class,
            reason,
            detail,
        }
    };

    if let Err(error) = crate::surge::crypto::verify_receipt_integrity_and_trust(receipt, trusted_pubkeys) {
        let reason = crate::surge::crypto::map_integrity_error(&error);
        return Err(reject(reason, alloc::format!("{error}")));
    }
    if receipt.generation_blake3 != candidate_gen {
        return Err(reject(
            crate::rising_tide::ReceiptRejectionReason::GenerationMismatch,
            alloc::format!("receipt generation `{}` != candidate `{candidate_gen}`", receipt.generation_blake3),
        ));
    }
    if !expected_repo_revs.is_empty() {
        match expected_repo_revs.get(&receipt.repo) {
            None => {
                return Err(reject(
                    crate::rising_tide::ReceiptRejectionReason::UnexpectedRepo,
                    alloc::format!("repo `{}` is not in expected_repo_revs", receipt.repo),
                ));
            }
            Some(expected_rev) if expected_rev != &receipt.git_rev => {
                return Err(reject(
                    crate::rising_tide::ReceiptRejectionReason::GitRevMismatch,
                    alloc::format!(
                        "repo `{}` git_rev `{}` != expected `{expected_rev}`",
                        receipt.repo,
                        receipt.git_rev
                    ),
                ));
            }
            Some(_) => {}
        }
    }
    if receipt.is_ttl_expired(now_unix_secs) {
        return Err(reject(
            crate::rising_tide::ReceiptRejectionReason::TtlExpired,
            alloc::format!(
                "receipt expired at {} (now={now_unix_secs})",
                receipt.recorded_at_unix_secs.saturating_add(receipt.ttl_secs)
            ),
        ));
    }
    debug_assert_eq!(receipt.generation_blake3, candidate_gen);
    debug_assert!(!receipt.is_ttl_expired(now_unix_secs));
    Ok(receipt_id)
}

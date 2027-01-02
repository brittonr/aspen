//! Slot-capacity boundary tests for the Rising-Tide promotion gate.

#![cfg(test)]

use super::gate::*;

struct BoundReceiptSpec<'a> {
    host: &'a str,
    status: crate::rising_tide::RisingTideStatus,
    gen_hex: &'a str,
}

fn signed_receipt(
    spec: BoundReceiptSpec<'_>,
    signing_key: &ed25519_dalek::SigningKey,
) -> Result<crate::rising_tide::RisingTideReceipt, crate::rising_tide::RisingTideError> {
    let mut receipt = crate::rising_tide::RisingTideReceipt {
        schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: alloc::string::String::from("Aspen"),
        git_rev: alloc::string::String::from("rev-1"),
        host: alloc::string::String::from(spec.host),
        arch: alloc::string::String::from("x86_64-linux"),
        generation_blake3: alloc::string::String::from(spec.gen_hex),
        provenance_class: crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: spec.status,
        recorded_at_unix_secs: 1_000,
        ttl_secs: 3_600,
        fabric_logical_tick: 1,
        profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
        replay_digest_blake3: Some(alloc::string::String::from(spec.gen_hex)),
        guest_image_closure_digest: Some(alloc::string::String::from(spec.gen_hex)),
        non_claims: alloc::vec![alloc::string::String::from("slot bound test")],
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    receipt.sign_with_key(signing_key)?;
    debug_assert!(!receipt.signer_key_id.is_empty());
    debug_assert!(!receipt.signature_hex.is_empty());
    Ok(receipt)
}

#[test]
fn capacity_overflow_fails_closed_even_when_overflowing_receipt_is_failed() {
    let key = ed25519_dalek::SigningKey::from_bytes(&[0x31; 32]);
    let trusted = [key.verifying_key()];
    let gen_hex = alloc::string::String::from(blake3::hash(b"slot-cap-gen").to_hex().as_str());
    let expected_revs = alloc::collections::BTreeMap::from([(
        alloc::string::String::from("Aspen"),
        alloc::string::String::from("rev-1"),
    )]);
    let receipts = [
        signed_receipt(
            BoundReceiptSpec {
                host: "host-a",
                status: crate::rising_tide::RisingTideStatus::Verified,
                gen_hex: &gen_hex,
            },
            &key,
        )
        .expect("sign host-a"),
        signed_receipt(
            BoundReceiptSpec {
                host: "host-b",
                status: crate::rising_tide::RisingTideStatus::Failed,
                gen_hex: &gen_hex,
            },
            &key,
        )
        .expect("sign host-b"),
    ];

    let verdict = evaluate_world_promotion_with_slot_limit(
        PromotionEvalInput {
            candidate_gen: &gen_hex,
            expected_repo_revs: &expected_revs,
            required_classes: &[crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm],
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
        verdict
            .rejected_receipts
            .iter()
            .any(|r| r.reason == crate::rising_tide::ReceiptRejectionReason::SlotCapacityExceeded),
        "expected SlotCapacityExceeded in rejected_receipts: {:?}",
        verdict.rejected_receipts
    );
    assert!(
        verdict.reasons.iter().any(|r| r.contains("slot capacity exceeded")),
        "expected capacity-exceeded reason: {:?}",
        verdict.reasons
    );
}

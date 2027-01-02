//! Top-level deterministic projection of Rising-Tide receipts into the 9-repo × 6-column fleet
//! capability matrix.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

/// Projects signed Rising-Tide receipts into the deterministic 9-repo × 6-column fleet capability
/// matrix (`OnixOS`, `Mantle`, `Aspen`, `Kiln`, `Noble`, `ChaosControl`, `Tile`, `Onix-Mesh`,
/// `Onix-Darwin`), requiring a non-empty `trusted_pubkeys` trust-root allowlist.
pub fn project_fleet_capability_matrix(
    receipts: &[crate::rising_tide::RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> super::FleetCapabilityMatrix {
    project_fleet_capability_matrix_with_trusted_keys(
        receipts,
        expected_repo_revs,
        expected_host_gens,
        now_unix_secs,
        trusted_pubkeys,
    )
}

/// Maximum distinct `(repo, provenance_class, host)` slots retained during matrix projection.
const MAX_RISING_TIDE_MATRIX_SLOTS: usize = 16_384;

/// Same projection as [`project_fleet_capability_matrix`], requiring signer key membership in a
/// non-empty `trusted_pubkeys` trust-root set.
pub fn project_fleet_capability_matrix_with_trusted_keys(
    receipts: &[crate::rising_tide::RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> super::FleetCapabilityMatrix {
    project_fleet_capability_matrix_with_slot_limit(
        &FleetInput {
            receipts,
            expected_repo_revs,
            expected_host_gens,
            now_unix_secs,
            trusted_pubkeys,
        },
        MAX_RISING_TIDE_MATRIX_SLOTS,
    )
}

struct FleetInput<'a> {
    receipts: &'a [crate::rising_tide::RisingTideReceipt],
    expected_repo_revs: &'a alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &'a alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &'a [ed25519_dalek::VerifyingKey],
}

type MatrixSlotMap<'a> = alloc::collections::BTreeMap<
    (&'static str, crate::rising_tide::RisingTideProvenanceClass, alloc::string::String),
    (alloc::string::String, &'a crate::rising_tide::RisingTideReceipt),
>;

fn collect_latest_matrix_slots<'a>(
    receipts: &'a [crate::rising_tide::RisingTideReceipt],
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
    max_slots: usize,
) -> (
    MatrixSlotMap<'a>,
    alloc::vec::Vec<crate::rising_tide::RejectedReceipt>,
    alloc::vec::Vec<alloc::string::String>,
) {
    let mut rejected_receipts = alloc::vec::Vec::with_capacity(receipts.len());
    let mut unmapped_receipt_blake3s = alloc::vec::Vec::with_capacity(receipts.len());
    let mut latest_by_slot: MatrixSlotMap<'a> = alloc::collections::BTreeMap::new();

    for receipt in receipts {
        let receipt_id = receipt.receipt_blake3();
        if let Err(error) = crate::surge::crypto::verify_receipt_integrity_and_trust(receipt, trusted_pubkeys) {
            rejected_receipts.push(crate::rising_tide::RejectedReceipt {
                receipt_blake3: receipt_id,
                repo: receipt.repo.clone(),
                host: receipt.host.clone(),
                provenance_class: receipt.provenance_class,
                reason: crate::surge::crypto::map_integrity_error(&error),
                detail: alloc::format!("{error}"),
            });
            continue;
        }
        let Some(canonical_repo) =
            crate::rising_tide::RISING_TIDE_REPOS.iter().copied().find(|repo| *repo == receipt.repo.as_str())
        else {
            unmapped_receipt_blake3s.push(receipt_id);
            continue;
        };
        let key = (canonical_repo, receipt.provenance_class, receipt.host.clone());
        let candidate_order = (receipt.recorded_at_unix_secs, receipt.fabric_logical_tick, receipt_id.as_str());
        if let Some(existing_slot) = latest_by_slot.get_mut(&key) {
            let existing_order =
                (existing_slot.1.recorded_at_unix_secs, existing_slot.1.fabric_logical_tick, existing_slot.0.as_str());
            if candidate_order > existing_order {
                *existing_slot = (receipt_id, receipt);
            }
        } else if latest_by_slot.len() < max_slots {
            latest_by_slot.insert(key, (receipt_id, receipt));
        } else {
            rejected_receipts.push(crate::rising_tide::RejectedReceipt {
                receipt_blake3: receipt_id,
                repo: receipt.repo.clone(),
                host: receipt.host.clone(),
                provenance_class: receipt.provenance_class,
                reason: crate::rising_tide::ReceiptRejectionReason::SlotCapacityExceeded,
                detail: alloc::format!("matrix slot capacity exceeded ({max_slots}); receipt rejected fail-closed"),
            });
        }
    }
    unmapped_receipt_blake3s.sort();
    debug_assert!(latest_by_slot.len() <= max_slots);
    debug_assert!(rejected_receipts.len() <= receipts.len());
    (latest_by_slot, rejected_receipts, unmapped_receipt_blake3s)
}

fn project_fleet_capability_matrix_with_slot_limit(
    input: &FleetInput<'_>,
    max_slots: usize,
) -> super::FleetCapabilityMatrix {
    let FleetInput {
        receipts,
        expected_repo_revs,
        expected_host_gens,
        now_unix_secs,
        trusted_pubkeys,
    } = *input;
    let (latest_by_slot, rejected_receipts, unmapped_receipt_blake3s) =
        collect_latest_matrix_slots(receipts, trusted_pubkeys, max_slots);

    let rows: alloc::vec::Vec<super::RepoCapabilityRow> = crate::rising_tide::RISING_TIDE_REPOS
        .into_iter()
        .map(|repo| {
            let mut cells: alloc::collections::BTreeMap<super::MatrixColumn, super::MatrixCell> =
                crate::rising_tide::RisingTideProvenanceClass::ALL
                    .into_iter()
                    .map(|class| {
                        let matching: alloc::vec::Vec<(&str, &crate::rising_tide::RisingTideReceipt)> = latest_by_slot
                            .iter()
                            .filter(|((slot_repo, slot_class, _), _)| *slot_repo == repo && *slot_class == class)
                            .map(|(_, (id, receipt))| (id.as_str(), *receipt))
                            .collect();
                        let cell = super::cells::build_provenance_cell(
                            &matching,
                            expected_repo_revs,
                            expected_host_gens,
                            now_unix_secs,
                        );
                        (super::MatrixColumn::from_provenance(class), cell)
                    })
                    .collect();
            let promotion_cell = super::cells::build_world_promotion_cell(&cells);
            cells.insert(super::MatrixColumn::WorldPromotion, promotion_cell);

            super::RepoCapabilityRow {
                repo: alloc::string::String::from(repo),
                expected_git_rev: expected_repo_revs.get(repo).cloned(),
                cells,
            }
        })
        .collect();
    debug_assert_eq!(rows.len(), crate::rising_tide::RISING_TIDE_REPOS.len());
    debug_assert!(latest_by_slot.len() <= max_slots);
    super::FleetCapabilityMatrix {
        schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_MATRIX_SCHEMA),
        evaluated_at_unix_secs: now_unix_secs,
        columns: alloc::vec::Vec::from(super::MatrixColumn::ALL),
        rows,
        rejected_receipts,
        unmapped_receipt_blake3s,
    }
}

#[cfg(test)]
mod slot_bound_tests {
    use super::*;

    #[test]
    fn capacity_overflow_records_rejected_receipt_fail_closed() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[0x32; 32]);
        let trusted = [key.verifying_key()];
        let gen_hex = alloc::string::String::from(blake3::hash(b"matrix-slot-gen").to_hex().as_str());
        let mut r1 = crate::rising_tide::RisingTideReceipt {
            schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
            repo: alloc::string::String::from("Aspen"),
            git_rev: alloc::string::String::from("rev-1"),
            host: alloc::string::String::from("host-a"),
            arch: alloc::string::String::from("x86_64-linux"),
            generation_blake3: gen_hex.clone(),
            provenance_class: crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm,
            status: crate::rising_tide::RisingTideStatus::Verified,
            recorded_at_unix_secs: 1_000,
            ttl_secs: 3_600,
            fabric_logical_tick: 1,
            profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
            replay_digest_blake3: Some(gen_hex.clone()),
            guest_image_closure_digest: Some(gen_hex),
            non_claims: alloc::vec![alloc::string::String::from("matrix slot test")],
            signer_key_id: alloc::string::String::new(),
            signature_hex: alloc::string::String::new(),
        };
        let mut r2 = r1.clone();
        r2.host = alloc::string::String::from("host-b");
        r1.sign_with_key(&key).expect("sign r1");
        r2.sign_with_key(&key).expect("sign r2");

        let empty_map = alloc::collections::BTreeMap::new();
        let receipts = [r1, r2];
        let matrix = project_fleet_capability_matrix_with_slot_limit(
            &FleetInput {
                receipts: &receipts,
                expected_repo_revs: &empty_map,
                expected_host_gens: &empty_map,
                now_unix_secs: 1_100,
                trusted_pubkeys: &trusted,
            },
            1,
        );
        assert!(
            matrix
                .rejected_receipts
                .iter()
                .any(|r| r.reason == crate::rising_tide::ReceiptRejectionReason::SlotCapacityExceeded),
            "expected SlotCapacityExceeded rejection: {:?}",
            matrix.rejected_receipts
        );
    }
}

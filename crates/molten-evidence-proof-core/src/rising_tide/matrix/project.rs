//! Top-level deterministic projection of Rising-Tide receipts into the 9-repo × 6-column fleet
//! capability matrix.

use super::FleetCapabilityMatrix;
use super::MatrixColumn;
use super::RepoCapabilityRow;
use super::cells::build_provenance_cell;
use super::cells::build_world_promotion_cell;
use crate::rising_tide::RISING_TIDE_MATRIX_SCHEMA;
use crate::rising_tide::RISING_TIDE_REPOS;
use crate::rising_tide::RejectedReceipt;
use crate::rising_tide::RisingTideProvenanceClass;
use crate::rising_tide::RisingTideReceipt;
use crate::rising_tide::crypto::map_integrity_error;
use crate::rising_tide::crypto::verify_receipt_integrity_and_trust;

/// Projects signed Rising-Tide receipts into the deterministic 9-repo × 6-column fleet capability
/// matrix (`OnixOS`, `Mantle`, `Aspen`, `Kiln`, `Noble`, `ChaosControl`, `Tile`, `Onix-Mesh`,
/// `Onix-Darwin`), requiring a non-empty `trusted_pubkeys` trust-root allowlist.
pub fn project_fleet_capability_matrix(
    receipts: &[RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> FleetCapabilityMatrix {
    project_fleet_capability_matrix_with_trusted_keys(
        receipts,
        expected_repo_revs,
        expected_host_gens,
        now_unix_secs,
        trusted_pubkeys,
    )
}

/// Same projection as [`project_fleet_capability_matrix`], requiring signer key membership in a
/// non-empty `trusted_pubkeys` trust-root set.
pub fn project_fleet_capability_matrix_with_trusted_keys(
    receipts: &[RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> FleetCapabilityMatrix {
    let mut rejected_receipts = alloc::vec::Vec::new();
    let mut unmapped_receipt_blake3s = alloc::vec::Vec::new();

    // Keep latest valid receipt per (repo, provenance_class, host) ordered by
    // (recorded_at_unix_secs, fabric_logical_tick, receipt_blake3).
    let mut latest_by_slot: alloc::collections::BTreeMap<
        (&str, RisingTideProvenanceClass, alloc::string::String),
        (alloc::string::String, &RisingTideReceipt),
    > = alloc::collections::BTreeMap::new();

    for receipt in receipts {
        let receipt_id = receipt.receipt_blake3();
        if let Err(error) = verify_receipt_integrity_and_trust(receipt, trusted_pubkeys) {
            rejected_receipts.push(RejectedReceipt {
                receipt_blake3: receipt_id,
                repo: receipt.repo.clone(),
                host: receipt.host.clone(),
                provenance_class: receipt.provenance_class,
                reason: map_integrity_error(&error),
                detail: alloc::format!("{error}"),
            });
            continue;
        }
        let Some(canonical_repo) = RISING_TIDE_REPOS.iter().copied().find(|repo| *repo == receipt.repo.as_str()) else {
            unmapped_receipt_blake3s.push(receipt_id);
            continue;
        };
        let key = (canonical_repo, receipt.provenance_class, receipt.host.clone());
        let candidate_order = (receipt.recorded_at_unix_secs, receipt.fabric_logical_tick, receipt_id.as_str());
        let replace = match latest_by_slot.get(&key) {
            None => true,
            Some((existing_id, existing)) => {
                let existing_order =
                    (existing.recorded_at_unix_secs, existing.fabric_logical_tick, existing_id.as_str());
                candidate_order > existing_order
            }
        };
        if replace {
            latest_by_slot.insert(key, (receipt_id, receipt));
        }
    }

    unmapped_receipt_blake3s.sort();

    let mut rows = alloc::vec::Vec::with_capacity(RISING_TIDE_REPOS.len());
    for repo in RISING_TIDE_REPOS {
        let mut cells = alloc::collections::BTreeMap::new();
        for class in RisingTideProvenanceClass::ALL {
            let matching: alloc::vec::Vec<(&str, &RisingTideReceipt)> = latest_by_slot
                .iter()
                .filter(|((slot_repo, slot_class, _), _)| *slot_repo == repo && *slot_class == class)
                .map(|(_, (id, receipt))| (id.as_str(), *receipt))
                .collect();
            let cell = build_provenance_cell(&matching, expected_repo_revs, expected_host_gens, now_unix_secs);
            cells.insert(MatrixColumn::from_provenance(class), cell);
        }
        let promotion_cell = build_world_promotion_cell(&cells);
        cells.insert(MatrixColumn::WorldPromotion, promotion_cell);

        rows.push(RepoCapabilityRow {
            repo: alloc::string::String::from(repo),
            expected_git_rev: expected_repo_revs.get(repo).cloned(),
            cells,
        });
    }

    FleetCapabilityMatrix {
        schema: alloc::string::String::from(RISING_TIDE_MATRIX_SCHEMA),
        evaluated_at_unix_secs: now_unix_secs,
        columns: alloc::vec::Vec::from(MatrixColumn::ALL),
        rows,
        rejected_receipts,
        unmapped_receipt_blake3s,
    }
}

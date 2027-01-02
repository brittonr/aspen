use super::*;

struct GridGenerations<'a> {
    desktop: &'a str,
    mac: &'a str,
    old: &'a str,
}

fn sample_grid_receipts(key: &ed25519_dalek::SigningKey, gens: GridGenerations<'_>) -> [RisingTideReceipt; 4] {
    [
        make_signed_receipt(key, SignedReceiptSpec {
            repo: "Aspen",
            git_rev: "ba34236e6",
            host: "britton-desktop",
            generation: gens.desktop,
            provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
            status: RisingTideStatus::Verified,
            recorded_at_unix_secs: 1000,
            ttl_secs: 600,
        }),
        make_signed_receipt(key, SignedReceiptSpec {
            repo: "Kiln",
            git_rev: "000000000",
            host: "britton-desktop",
            generation: gens.old,
            provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
            status: RisingTideStatus::Verified,
            recorded_at_unix_secs: 1000,
            ttl_secs: 600,
        }),
        make_signed_receipt(key, SignedReceiptSpec {
            repo: "Onix-Darwin",
            git_rev: "darwin-rev",
            host: "britton-mac-pro",
            generation: gens.mac,
            provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
            status: RisingTideStatus::NotApplicable,
            recorded_at_unix_secs: 1000,
            ttl_secs: 600,
        }),
        make_signed_receipt(key, SignedReceiptSpec {
            repo: "Mantle",
            git_rev: "mantle-rev",
            host: "britton-desktop",
            generation: gens.desktop,
            provenance_class: RisingTideProvenanceClass::LoopbackUnit,
            status: RisingTideStatus::Verified,
            recorded_at_unix_secs: 1000,
            ttl_secs: 600,
        }),
    ]
}

fn cell_state(matrix: &FleetCapabilityMatrix, repo: &str, col: MatrixColumn) -> MatrixCellState {
    matrix.rows.iter().find(|r| r.repo == repo).expect("repo row").cells[&col].state
}

#[test]
fn fleet_capability_grid_projects_9_repos_by_6_columns_deterministically() {
    let key = test_signing_key(33);
    let gen_desktop = test_gen_hex("desktop-gen-v1");
    let gen_mac = test_gen_hex("mac-gen-v1");
    let gen_old = test_gen_hex("old-gen-v0");

    let expected_revs = alloc::collections::BTreeMap::from([
        (alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6")),
        (alloc::string::String::from("Kiln"), alloc::string::String::from("111111111")),
    ]);
    let expected_gens = alloc::collections::BTreeMap::from([
        (alloc::string::String::from("britton-desktop"), gen_desktop.clone()),
        (alloc::string::String::from("britton-mac-pro"), gen_mac.clone()),
    ]);
    let receipts = sample_grid_receipts(&key, GridGenerations {
        desktop: &gen_desktop,
        mac: &gen_mac,
        old: &gen_old,
    });
    let trusted = [key.verifying_key()];
    let matrix = project_fleet_capability_matrix(&receipts, &expected_revs, &expected_gens, 1200, &trusted);

    let empty_matrix = project_fleet_capability_matrix(&receipts[..2], &expected_revs, &expected_gens, 1200, &[]);
    assert_eq!(empty_matrix.rejected_receipts.len(), 2);
    assert!(empty_matrix.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::UntrustedSigner));
    assert_eq!(
        cell_state(&empty_matrix, "Aspen", MatrixColumn::DeterministicChaosControlVm),
        MatrixCellState::NotRecorded
    );

    assert_eq!((matrix.rows.len(), matrix.columns.len()), (9, 6));
    let repo_names: alloc::vec::Vec<&str> = matrix.rows.iter().map(|r| r.repo.as_str()).collect();
    assert_eq!(repo_names, RISING_TIDE_REPOS);
    assert!(matrix.rows.iter().all(|row| row.cells.len() == 6));

    let aspen = matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].receipt_blake3_refs, alloc::vec![
        receipts[0].receipt_blake3()
    ]);
    assert!(!aspen.cells[&MatrixColumn::DeterministicChaosControlVm].non_claims.is_empty());
    assert_eq!(aspen.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Verified);

    assert_eq!(cell_state(&matrix, "Kiln", MatrixColumn::FreshPhysicalHost), MatrixCellState::Stale);
    assert_eq!(cell_state(&matrix, "Kiln", MatrixColumn::WorldPromotion), MatrixCellState::Stale);
    assert_eq!(
        cell_state(&matrix, "Onix-Darwin", MatrixColumn::DeterministicChaosControlVm),
        MatrixCellState::NotApplicable
    );
    assert_eq!(cell_state(&matrix, "Onix-Darwin", MatrixColumn::WorldPromotion), MatrixCellState::NotApplicable);
    assert_eq!(cell_state(&matrix, "Mantle", MatrixColumn::LoopbackUnit), MatrixCellState::Verified);
    assert_eq!(cell_state(&matrix, "Mantle", MatrixColumn::WorldPromotion), MatrixCellState::NotRecorded);
    assert_eq!(cell_state(&matrix, "OnixOS", MatrixColumn::LoopbackUnit), MatrixCellState::NotRecorded);
}

fn sample_tampered_and_ttl_receipts(
    trusted_key: &ed25519_dalek::SigningKey,
    untrusted_key: &ed25519_dalek::SigningKey,
    gen_a: &str,
) -> alloc::vec::Vec<RisingTideReceipt> {
    let mut tampered = make_signed_receipt(trusted_key, SignedReceiptSpec {
        repo: "Tile",
        git_rev: "rev-1",
        host: "aspen1",
        generation: gen_a,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    tampered.git_rev = alloc::string::String::from("rev-forged");
    let untrusted = make_signed_receipt(untrusted_key, SignedReceiptSpec {
        repo: "Noble",
        git_rev: "rev-2",
        host: "aspen1",
        generation: gen_a,
        provenance_class: RisingTideProvenanceClass::CrossHostLive,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let old_fail = make_signed_receipt(trusted_key, SignedReceiptSpec {
        repo: "ChaosControl",
        git_rev: "rev-3",
        host: "britton-desktop",
        generation: gen_a,
        provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: RisingTideStatus::Failed,
        recorded_at_unix_secs: 900,
        ttl_secs: 600,
    });
    let new_pass = make_signed_receipt(trusted_key, SignedReceiptSpec {
        repo: "ChaosControl",
        git_rev: "rev-3",
        host: "britton-desktop",
        generation: gen_a,
        provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1100,
        ttl_secs: 600,
    });
    let expired = make_signed_receipt(trusted_key, SignedReceiptSpec {
        repo: "Onix-Mesh",
        git_rev: "rev-4",
        host: "aspen2",
        generation: gen_a,
        provenance_class: RisingTideProvenanceClass::CrossHostLive,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 500,
        ttl_secs: 100,
    });
    debug_assert_eq!(tampered.git_rev, "rev-forged");
    debug_assert!(expired.is_ttl_expired(1200));
    alloc::vec![tampered, untrusted, old_fail, new_pass, expired]
}

#[test]
fn grid_rejects_tampered_untrusted_and_handles_superseding_and_ttl() {
    let trusted_key = test_signing_key(41);
    let untrusted_key = test_signing_key(42);
    let gen_a = test_gen_hex("gen-a");
    let empty_map = alloc::collections::BTreeMap::new();
    let receipts = sample_tampered_and_ttl_receipts(&trusted_key, &untrusted_key, &gen_a);

    let matrix = project_fleet_capability_matrix_with_trusted_keys(&receipts, &empty_map, &empty_map, 1200, &[
        trusted_key.verifying_key(),
    ]);

    assert_eq!(matrix.rejected_receipts.len(), 2);
    assert_eq!(cell_state(&matrix, "Tile", MatrixColumn::FreshPhysicalHost), MatrixCellState::NotRecorded);
    assert_eq!(cell_state(&matrix, "Noble", MatrixColumn::CrossHostLive), MatrixCellState::NotRecorded);
    assert_eq!(
        cell_state(&matrix, "ChaosControl", MatrixColumn::DeterministicChaosControlVm),
        MatrixCellState::Verified
    );
    assert_eq!(cell_state(&matrix, "Onix-Mesh", MatrixColumn::CrossHostLive), MatrixCellState::Stale);
}

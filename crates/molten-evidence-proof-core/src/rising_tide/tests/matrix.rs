use super::*;

#[test]
fn fleet_capability_matrix_projects_9_repos_by_6_columns_deterministically() {
    let key = test_signing_key(33);
    let gen_desktop = test_gen_hex("desktop-gen-v1");
    let gen_mac = test_gen_hex("mac-gen-v1");
    let gen_old = test_gen_hex("old-gen-v0");

    let mut expected_revs = alloc::collections::BTreeMap::new();
    expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));
    expected_revs.insert(alloc::string::String::from("Kiln"), alloc::string::String::from("111111111"));

    let mut expected_gens = alloc::collections::BTreeMap::new();
    expected_gens.insert(alloc::string::String::from("britton-desktop"), gen_desktop.clone());
    expected_gens.insert(alloc::string::String::from("britton-mac-pro"), gen_mac.clone());

    let aspen_vm = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "britton-desktop",
        &gen_desktop,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let kiln_stale = make_signed_receipt(
        &key,
        "Kiln",
        "000000000",
        "britton-desktop",
        &gen_old,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let darwin_na = make_signed_receipt(
        &key,
        "Onix-Darwin",
        "darwin-rev",
        "britton-mac-pro",
        &gen_mac,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::NotApplicable,
        1000,
        600,
    );
    let mantle_unit_only = make_signed_receipt(
        &key,
        "Mantle",
        "mantle-rev",
        "britton-desktop",
        &gen_desktop,
        RisingTideProvenanceClass::LoopbackUnit,
        RisingTideStatus::Verified,
        1000,
        600,
    );

    let trusted = [key.verifying_key()];
    let matrix = project_fleet_capability_matrix(
        &[aspen_vm.clone(), kiln_stale.clone(), darwin_na, mantle_unit_only],
        &expected_revs,
        &expected_gens,
        1200,
        &trusted,
    );

    // Empty trusted_pubkeys MUST fail closed and reject every self-signed receipt.
    let empty_matrix =
        project_fleet_capability_matrix(&[aspen_vm.clone(), kiln_stale], &expected_revs, &expected_gens, 1200, &[]);
    assert_eq!(empty_matrix.rejected_receipts.len(), 2);
    assert!(
        empty_matrix
            .rejected_receipts
            .iter()
            .all(|rejected| rejected.reason == ReceiptRejectionReason::UntrustedSigner)
    );
    let empty_aspen = empty_matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
    assert_eq!(empty_aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotRecorded);

    assert_eq!(matrix.rows.len(), 9);
    assert_eq!(matrix.columns.len(), 6);
    let repo_names: alloc::vec::Vec<&str> = matrix.rows.iter().map(|r| r.repo.as_str()).collect();
    assert_eq!(repo_names, RISING_TIDE_REPOS);
    for row in &matrix.rows {
        assert_eq!(row.cells.len(), 6);
    }

    let aspen = matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].receipt_blake3_refs, alloc::vec![
        aspen_vm.receipt_blake3()
    ]);
    assert!(!aspen.cells[&MatrixColumn::DeterministicChaosControlVm].non_claims.is_empty());
    assert_eq!(aspen.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Verified);

    let kiln = matrix.rows.iter().find(|r| r.repo == "Kiln").expect("Kiln row");
    assert_eq!(kiln.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::Stale);
    assert_eq!(kiln.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Stale);

    let darwin = matrix.rows.iter().find(|r| r.repo == "Onix-Darwin").expect("Onix-Darwin row");
    assert_eq!(darwin.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotApplicable);
    assert_eq!(darwin.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotApplicable);

    // Unit tests alone cannot mark WorldPromotion as Verified.
    let mantle = matrix.rows.iter().find(|r| r.repo == "Mantle").expect("Mantle row");
    assert_eq!(mantle.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::Verified);
    assert_eq!(mantle.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotRecorded);

    let onixos = matrix.rows.iter().find(|r| r.repo == "OnixOS").expect("OnixOS row");
    assert_eq!(onixos.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::NotRecorded);
}

#[test]
fn matrix_rejects_tampered_untrusted_and_handles_superseding_and_ttl() {
    let trusted_key = test_signing_key(41);
    let untrusted_key = test_signing_key(42);
    let gen_a = test_gen_hex("gen-a");

    let expected_revs = alloc::collections::BTreeMap::new();
    let expected_gens = alloc::collections::BTreeMap::new();

    // Tampered receipt must never verify a cell.
    let mut tampered = make_signed_receipt(
        &trusted_key,
        "Tile",
        "rev-1",
        "aspen1",
        &gen_a,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    tampered.git_rev = alloc::string::String::from("rev-forged");

    // Untrusted receipt must be rejected when trusted_pubkeys is supplied.
    let untrusted = make_signed_receipt(
        &untrusted_key,
        "Noble",
        "rev-2",
        "aspen1",
        &gen_a,
        RisingTideProvenanceClass::CrossHostLive,
        RisingTideStatus::Verified,
        1000,
        600,
    );

    // Newer Verified supersedes older Failed on same host -> Verified.
    let old_fail = make_signed_receipt(
        &trusted_key,
        "ChaosControl",
        "rev-3",
        "britton-desktop",
        &gen_a,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Failed,
        900,
        600,
    );
    let new_pass = make_signed_receipt(
        &trusted_key,
        "ChaosControl",
        "rev-3",
        "britton-desktop",
        &gen_a,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1100,
        600,
    );

    // Expired TTL -> Stale.
    let expired = make_signed_receipt(
        &trusted_key,
        "Onix-Mesh",
        "rev-4",
        "aspen2",
        &gen_a,
        RisingTideProvenanceClass::CrossHostLive,
        RisingTideStatus::Verified,
        500,
        100,
    );

    let matrix = project_fleet_capability_matrix_with_trusted_keys(
        &[tampered, untrusted, old_fail, new_pass, expired],
        &expected_revs,
        &expected_gens,
        1200,
        &[trusted_key.verifying_key()],
    );

    assert_eq!(matrix.rejected_receipts.len(), 2);
    let tile = matrix.rows.iter().find(|r| r.repo == "Tile").expect("Tile row");
    assert_eq!(tile.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::NotRecorded);

    let noble = matrix.rows.iter().find(|r| r.repo == "Noble").expect("Noble row");
    assert_eq!(noble.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::NotRecorded);

    let cc = matrix.rows.iter().find(|r| r.repo == "ChaosControl").expect("ChaosControl row");
    assert_eq!(cc.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);

    let mesh = matrix.rows.iter().find(|r| r.repo == "Onix-Mesh").expect("Onix-Mesh row");
    assert_eq!(mesh.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::Stale);
}

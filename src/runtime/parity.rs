//! Byte parity for the vat fixtures that stay in the shell after `molten-dataspace-core` was
//! extracted: every fixture ref below was captured by running the fixture on the code before the
//! extraction (commit `05bd8e440`), so any drift in the kernel's canonical bytes or in the shell's
//! fixture encoders fails here.

/// The refs the pre-extraction code produced, in fixture order.
const PRE_EXTRACTION_REFS: [(&str, &str); 12] = [
    ("vat-run", "blake3:574a3735be5e6915df48cfd9e109bcbb08ef11c6d93dd5f51379dea7f9dbf979"),
    ("vat-snapshot", "blake3:ccc76e94d12c3d2df469ce952e50d6ab496b3dcfc540fd2c2018535812abe4c3"),
    ("vat-snapshot-fixture", "blake3:c451f6ed2c4a1e6575d65f9b8ae7dc7393b0eb520a3570572acdef386f3beb0d"),
    ("vat-promise", "blake3:4b5b87ea79825445a190d216f1c30d46d90483b8ebde8bd6a5beb5aa5a3eac2e"),
    ("vat-ambient", "blake3:b4e7b89b4a27ea0d20b91cce14d25748c4e471eb8d8139f574b0e59255e6e243"),
    ("vat-rights", "blake3:1852c5e452ef91b23540c036baa357ba4a45a609b79076c7ee13378aafee5d67"),
    ("vat-distributed", "blake3:f4b3a29b84c30740a60842ffaae725943916e0f843629ae5d4b4e0461b1acb0d"),
    ("vat-restore", "blake3:7f02de3f5e2a2edbdc2105610f4c13d1278e412a771024380b8e3d3c4fbb233c"),
    ("vat-time-travel", "blake3:e374b6d51bbe64a888807d3af35e85edeb9e6729b1499a237d5d20bca333518d"),
    ("vat-replay", "blake3:43213e5023106e79fb5073705d1370b6a8bdbf416425e345d47d61ba2e427bbf"),
    ("vat-graph", "blake3:35cbaf39a18102551438fbf0888d82ca1a36f708133340b49a96848b15f07951"),
    ("vat-storage", "blake3:920ae668d9c7cca7d6d8cbab6d8a49842b6903c01a83fe40b524930875441b85"),
];

/// The refs the fixtures produce now, labelled as in [`PRE_EXTRACTION_REFS`].
fn observed_refs() -> crate::error::Result<Vec<(&'static str, String)>> {
    let snapshot = super::run_vat_snapshot_fixture()?;
    Ok(vec![
        ("vat-run", super::run_vat_fixture()?.run_ref),
        ("vat-snapshot", snapshot.snapshot_ref),
        ("vat-snapshot-fixture", snapshot.fixture_ref),
        ("vat-promise", super::run_vat_promise_fixture()?.fixture_ref),
        ("vat-ambient", super::run_vat_ambient_authority_fixture()?.fixture_ref),
        ("vat-rights", super::run_vat_rights_fixture()?.fixture_ref),
        ("vat-distributed", super::run_vat_distributed_ref_fixture()?.fixture_ref),
        ("vat-restore", super::run_vat_restore_fixture()?.fixture_ref),
        ("vat-time-travel", super::run_vat_time_travel_fixture()?.fixture_ref),
        ("vat-replay", super::run_vat_replay_fixture()?.fixture_ref),
        ("vat-graph", super::run_vat_authority_graph_fixture()?.fixture_ref),
        ("vat-storage", super::run_vat_portable_storage_fixture()?.fixture_ref),
    ])
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn vat_fixture_refs_match_the_pre_extraction_capture() {
    let observed = observed_refs().expect("vat fixtures run");
    let expected = PRE_EXTRACTION_REFS.map(|(label, reference)| (label, reference.to_owned()));
    assert_eq!(observed, expected);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn vat_fixture_refs_are_distinct_canonical_refs() {
    let observed = observed_refs().expect("vat fixtures run");
    let distinct = observed.iter().map(|(_, reference)| reference.as_str()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), observed.len());
    for (label, reference) in &observed {
        assert!(crate::preserves_rail::validate_content_ref(reference).is_ok(), "{label} ref is not canonical");
    }
}

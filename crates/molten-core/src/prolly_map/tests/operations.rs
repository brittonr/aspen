use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.prolly_map.history_independence]
// r[verify molten.prolly_map.diff]
#[test]
fn edits_share_blocks_and_diff_remains_complete_and_policy_neutral() {
    let profile = profile();
    let prior = build();
    let original = entry(UPDATE_INDEX);
    let updated = SemanticEntry {
        key: original.key.clone(),
        value: vec![UPDATED_VALUE_BYTE; VALUE_BYTES],
    };
    let plan = plan_edits(&profile, &prior.snapshot, &[IndexEdit::Update(updated.clone())]).expect("edit plan");
    assert!(plan.reused_block_count > 0);
    assert!(plan.staged_blocks.len() < plan.next.snapshot.blocks.len());

    let diff = delta_maps(&profile, &prior.snapshot, &plan.next.snapshot).expect("complete diff");
    assert_eq!(diff.records.len(), 1);
    assert_eq!(diff.records[0].kind, DiffKind::Modified);
    assert_eq!(diff.records[0].key, updated.key);
    assert!(diff.complete);
    assert!(!diff.selects_merge_winner);
    assert!(diff.shared_node_count > 0);
}

#[test]
fn insert_update_delete_and_diff_failure_paths_are_explicit() {
    let profile = profile();
    let prior = build();
    let existing = entry(0);
    assert!(
        plan_edits(&profile, &prior.snapshot, &[IndexEdit::Insert(existing.clone())])
            .expect_err("insert existing")
            .contains(&MerkleError::EditInsertExisting(existing.key.clone()))
    );

    let missing = SemanticEntry {
        key: b"missing".to_vec(),
        value: b"value".to_vec(),
    };
    assert!(
        plan_edits(&profile, &prior.snapshot, &[IndexEdit::Update(missing.clone())])
            .expect_err("update missing")
            .contains(&MerkleError::EditUpdateMissing(missing.key.clone()))
    );
    assert!(
        plan_edits(&profile, &prior.snapshot, &[IndexEdit::Delete(missing.key.clone())])
            .expect_err("delete missing")
            .contains(&MerkleError::EditDeleteMissing(missing.key))
    );

    let deletion =
        plan_edits(&profile, &prior.snapshot, &[IndexEdit::Delete(entry(DELETE_INDEX).key)]).expect("delete existing");
    let diff = delta_maps(&profile, &prior.snapshot, &deletion.next.snapshot).expect("delete diff");
    assert_eq!(diff.records.len(), 1);
    assert_eq!(diff.records[0].kind, DiffKind::Removed);
}

// r[verify molten.prolly_map.benchmark]
#[test]
fn bounded_measurements_do_not_become_correctness_or_extraction_claims() {
    let profile = profile();
    let prior = build();
    let changed = SemanticEntry {
        key: entry(UPDATE_INDEX).key,
        value: vec![UPDATED_VALUE_BYTE; VALUE_BYTES],
    };
    let edit = plan_edits(&profile, &prior.snapshot, &[IndexEdit::Update(changed)]).expect("edit");
    let diff = delta_maps(&profile, &prior.snapshot, &edit.next.snapshot).expect("diff");
    let facts = facts_from_snapshot(&profile, &edit.next.snapshot).expect("facts");
    let all_nodes = edit.next.snapshot.blocks.iter().map(|block| block.node_ref.clone()).collect::<Vec<_>>();
    let gc = plan_gc(&profile, &all_nodes, core::slice::from_ref(&edit.next.snapshot.root.top_node_ref), &[], &facts)
        .expect("gc plan");
    let result = benchmark_index(&edit.next, &edit, &diff, &gc, RestartVerification::Verified).expect("benchmark");
    assert!(!result.timing_proves_correctness);
    assert!(result.block_count > 0);
    assert!(result.logical_bytes > 0);

    let mut overclaim = gc;
    overclaim.deletion_authorized = true;
    assert!(
        benchmark_index(&edit.next, &edit, &diff, &overclaim, RestartVerification::Verified)
            .expect_err("deletion overclaim")
            .contains(&MerkleError::BenchmarkOverclaim)
    );
}

// r[verify molten.prolly.cache]
#[test]
fn cache_retention_never_changes_a_validation_outcome() {
    let profile = work::small_profile();
    let prior = work::small_build(&profile);
    let next = plan_edits_reference(&profile, &prior.snapshot, &[IndexEdit::Update(work::small_entry(
        work::SmallEntrySpec {
            index: work::SMALL_ENTRY_COUNT,
            fill: b'z',
            value_bytes: work::SMALL_VALUE_BYTES,
        },
    ))])
    .expect("edit")
    .next;
    let baseline = [
        validate_snapshot(&profile, &prior.snapshot).expect("prior"),
        validate_snapshot(&profile, &next.snapshot).expect("next"),
    ];
    for (probation, protected) in [(0, 0), (1, 0), (1, 1), (2, 1), (4, 4), (512, 512)] {
        let mut cache = DecodedNodeMemo::new(MemoCapacity {
            max_probation_entries: probation,
            max_protected_entries: protected,
        });
        for (snapshot, expected) in [&prior.snapshot, &next.snapshot].into_iter().zip(&baseline) {
            let read = validate_snapshot_cached(&profile, snapshot, &mut cache).expect("cached validation");
            assert_eq!(read.root_ref, expected.root_ref);
            assert_eq!(read.entries, expected.entries);
            assert_eq!(read.closure, expected.closure);
            assert_eq!(read.graph_facts, expected.graph_facts);
            assert_eq!(read.leaf_spans, expected.leaf_spans);
            assert_eq!(read.visited_nodes, expected.visited_nodes);
        }
    }
}

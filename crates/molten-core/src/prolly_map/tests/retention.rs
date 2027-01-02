use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.prolly_map.retention]
#[test]
fn complete_graph_plans_candidates_but_never_grants_deletion() {
    let profile = profile();
    let old = build();
    let changed = SemanticEntry {
        key: entry(UPDATE_INDEX).key,
        value: vec![UPDATED_VALUE_BYTE; VALUE_BYTES],
    };
    let edit = plan_edits(&profile, &old.snapshot, &[IndexEdit::Update(changed)]).expect("edit");
    let all_nodes = old
        .snapshot
        .blocks
        .iter()
        .chain(&edit.next.snapshot.blocks)
        .map(|block| block.node_ref.clone())
        .collect::<Vec<_>>();
    let facts = merged_facts(&profile, &[&old.snapshot, &edit.next.snapshot]);
    let plan = plan_gc(&profile, &all_nodes, core::slice::from_ref(&edit.next.snapshot.root.top_node_ref), &[], &facts)
        .expect("complete plan");
    assert!(plan.complete);
    assert!(!plan.deletion_authorized);
    assert!(!plan.candidate_unreachable.is_empty());

    let pinned = plan_gc(
        &profile,
        &all_nodes,
        core::slice::from_ref(&edit.next.snapshot.root.top_node_ref),
        core::slice::from_ref(&old.snapshot.root.top_node_ref),
        &facts,
    )
    .expect("pinned plan");
    assert!(pinned.candidate_unreachable.len() < plan.candidate_unreachable.len());
    assert!(!pinned.deletion_authorized);
}

#[test]
fn incomplete_graph_and_duplicate_facts_fail_closed() {
    let profile = profile();
    let build = build();
    let all_nodes = build.snapshot.blocks.iter().map(|block| block.node_ref.clone()).collect::<Vec<_>>();
    let mut facts = facts_from_snapshot(&profile, &build.snapshot).expect("facts");
    let removed = facts.pop().expect("fact");
    let incomplete =
        plan_gc(&profile, &all_nodes, core::slice::from_ref(&build.snapshot.root.top_node_ref), &[], &facts)
            .expect("incomplete plan");
    assert!(!incomplete.complete);
    assert!(!incomplete.deletion_authorized);
    assert!(incomplete.diagnostics.iter().any(|item| item.contains("missing-graph-fact")));

    facts.push(removed.clone());
    facts.push(removed.clone());
    assert!(
        plan_gc(&profile, &all_nodes, core::slice::from_ref(&build.snapshot.root.top_node_ref), &[], &facts,)
            .expect_err("duplicate fact")
            .contains(&MerkleError::DuplicateGraphFact(removed.node_ref.as_str().to_string()))
    );
}

fn merged_facts(profile: &MerkleSpec, snapshots: &[&IndexSnapshot]) -> Vec<GraphFact> {
    snapshots
        .iter()
        .flat_map(|snapshot| facts_from_snapshot(profile, snapshot).expect("snapshot facts"))
        .map(|fact| (fact.node_ref.as_str().to_string(), fact))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_values()
        .collect()
}

// r[verify molten.prolly.cache]
#[test]
fn a_hot_working_set_survives_a_scan_and_eviction_stays_reachable() {
    let profile = work::small_profile();
    let blocks = work::small_build(&profile).snapshot.blocks;
    assert!(blocks.len() > 8, "the scan has more nodes than the cache holds");
    let mut cache = DecodedNodeMemo::new(MemoCapacity {
        max_probation_entries: 2,
        max_protected_entries: 2,
    });
    for hot in &blocks[..2] {
        decode_block_cached(&profile, hot, &mut cache).expect("first decode");
        let (_, is_decoded) = decode_block_cached(&profile, hot, &mut cache).expect("second decode");
        assert!(!is_decoded, "the second decode is a hit");
    }
    for scanned in &blocks[2..] {
        decode_block_cached(&profile, scanned, &mut cache).expect("scan decode");
    }
    for hot in &blocks[..2] {
        let key = DecodedNodeKey::for_block(&profile, &hot.node_ref);
        assert!(cache.is_protected(&key), "the hot node survives the scan");
    }
    assert!(cache.stats().evictions > 0, "the scan exercises eviction");
    assert!(cache.len() <= 4, "the cache stays inside its bounds");
}

// r[verify molten.prolly.cache]
#[test]
fn a_cache_hit_requires_the_same_identity_and_bytes_and_never_replaces_an_entry() {
    let profile = work::small_profile();
    let blocks = work::small_build(&profile).snapshot.blocks;
    let block = &blocks[0];
    let mut cache = DecodedNodeMemo::new(MemoCapacity {
        max_probation_entries: 8,
        max_protected_entries: 8,
    });
    let (node, _) = decode_block_cached(&profile, block, &mut cache).expect("decode");

    let mut tampered = block.clone();
    let last = tampered.bytes.len() - 1;
    tampered.bytes[last] ^= 0x01;
    assert!(
        decode_block_cached(&profile, &tampered, &mut cache).is_err(),
        "tampered bytes under a cached reference are decoded and rejected"
    );

    let mut other_codec = DecodedNodeKey::for_block(&profile, &block.node_ref);
    other_codec.format_version += 1;
    assert!(cache.get(&other_codec, &block.bytes).is_none(), "another codec version misses");

    let key = DecodedNodeKey::for_block(&profile, &block.node_ref);
    let other_node = decode_block(&profile, &blocks[1]).expect("other node");
    cache.insert(key.clone(), block.bytes.clone(), other_node);
    assert_eq!(cache.get(&key, &block.bytes), Some(node), "an existing entry is never replaced");
}

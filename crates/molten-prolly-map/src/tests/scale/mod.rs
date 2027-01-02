//! Baseline scale profile for `crates/molten-prolly-map` at 1k / 4,096 / 10k / 100k entries
//! supporting `evaluate-molten-prolly-world-storage-convergence`.
//!
//! Measures honest batch-seed, single-key edit, point-lookup latency, and block
//! byte footprint, and explicitly records the upstream `MAX_ENTRIES = 4_096`
//! single-map ceiling in `molten-core`.

use molten_core::prolly_map::*;

use super::super::*;

const PROFILE_VALUE_BYTES: usize = 128;
const POINT_LOOKUP_SAMPLES: usize = 64;

struct SeedStats {
    shard_cap: usize,
    shard_count: usize,
    total_blocks: usize,
    total_bytes: usize,
    max_height: u16,
    mid_global_index: usize,
    mid_shard_idx: usize,
    mid_shard_id: String,
    mid_root: PublishedTreeRoot,
    mid_snapshot: IndexSnapshot,
    elapsed: std::time::Duration,
}

fn make_entry(index: usize, fill: u8) -> SemanticEntry {
    SemanticEntry {
        key: format!("rec:{index:08}").into_bytes(),
        value: vec![fill; PROFILE_VALUE_BYTES],
    }
}

fn total_block_bytes(snapshot: &IndexSnapshot) -> usize {
    snapshot.blocks.iter().map(|block| block.bytes.len()).sum()
}

fn seed_shards(
    clock: &cap_std::time::MonotonicClock,
    store: &mut LocalTreeBlockBackend,
    profile: &MerkleSpec,
    label: &str,
    total_entries: usize,
) -> SeedStats {
    let shard_cap = usize::try_from(profile.limits.max_entries).expect("max_entries");
    let shard_count = total_entries.div_ceil(shard_cap);
    assert!(shard_count > 0);
    let seed_start = clock.now();
    let mut total_blocks = 0usize;
    let mut total_bytes = 0usize;
    let mut max_height = 0u16;
    let mut mid_shard_id = String::new();
    let mut mid_shard_root: Option<PublishedTreeRoot> = None;
    let mut mid_shard_snapshot: Option<IndexSnapshot> = None;
    let mid_global_index = total_entries / 2;
    let mid_shard_idx = mid_global_index.checked_div(shard_cap).expect("non-zero shard_cap");

    for shard in 0..shard_count {
        let start = shard * shard_cap;
        let end = (start + shard_cap).min(total_entries);
        let entries = (start..end).map(|i| make_entry(i, b'a')).collect::<Vec<_>>();
        let built = construct_index(profile, &entries).expect("build prolly shard");
        let empty = construct_index(profile, &[]).expect("empty map");
        let plan = EditPlan {
            profile_ref: profile.profile_ref.clone(),
            prior_root_ref: empty.snapshot.root.root_ref.clone(),
            edit_count: u32::try_from(entries.len()).expect("edit count"),
            staged_blocks: built.snapshot.blocks.clone(),
            reused_block_count: 0,
            strategy: EditStrategy::FullRebuild,
            leaves_encoded: 0,
            work: MerkleWorkCounters::default(),
            next: built,
        };
        let map_id = format!("bench-{label}-s{shard:02}");
        let expected = ExpectedTreeRoot {
            root_ref: None,
            generation: 0,
        };
        let receipt = publish_edit(store, &map_id, &expected, &plan).expect("publish seed");
        assert_eq!(receipt.status, PublicationStatus::Applied);

        total_blocks += plan.next.snapshot.blocks.len();
        total_bytes += total_block_bytes(&plan.next.snapshot);
        max_height = max_height.max(plan.next.snapshot.root.height);

        if shard == mid_shard_idx {
            let published = store.read_root(&map_id).expect("read root").expect("root");
            mid_shard_id = map_id;
            mid_shard_root = Some(published);
            mid_shard_snapshot = Some(plan.next.snapshot);
        }
    }

    SeedStats {
        shard_cap,
        shard_count,
        total_blocks,
        total_bytes,
        max_height,
        mid_global_index,
        mid_shard_idx,
        mid_shard_id,
        mid_root: mid_shard_root.expect("mid shard root"),
        mid_snapshot: mid_shard_snapshot.expect("mid shard snapshot"),
        elapsed: clock.elapsed(seed_start),
    }
}

fn measure_point_lookup_us(
    clock: &cap_std::time::MonotonicClock,
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    seed: &SeedStats,
    total_entries: usize,
) -> f64 {
    let shard_start = seed.mid_shard_idx * seed.shard_cap;
    let shard_len = ((seed.mid_shard_idx + 1) * seed.shard_cap).min(total_entries) - shard_start;
    let expected_updated_value = vec![b'z'; PROFILE_VALUE_BYTES];
    let lookup_start = clock.now();
    for sample in 0..POINT_LOOKUP_SAMPLES {
        let shard_entry_index = (sample * 17).checked_rem(shard_len).expect("non-zero shard_len");
        let idx = shard_start + shard_entry_index;
        let key = format!("rec:{idx:08}").into_bytes();
        let found = point_lookup(profile, snapshot, &key).expect("point read").expect("entry present");
        if idx == seed.mid_global_index {
            assert_eq!(found.value, expected_updated_value);
        }
    }
    clock.elapsed(lookup_start).as_secs_f64() * 1_000_000.0 / (POINT_LOOKUP_SAMPLES as f64)
}

fn measure_partitioned(
    clock: &cap_std::time::MonotonicClock,
    store: &mut LocalTreeBlockBackend,
    profile: &MerkleSpec,
    label: &str,
    total_entries: usize,
) {
    let seed = seed_shards(clock, store, profile, label, total_entries);

    // 2. Single-key edit (in-memory plan_edits + durable publish_edit, AND end-to-end with
    //    load_snapshot from redb).
    let target_entry = make_entry(seed.mid_global_index, b'z');
    let edit_plan_start = clock.now();
    let update =
        plan_edits(profile, &seed.mid_snapshot, &[IndexEdit::Update(target_entry)]).expect("plan single-key edit");
    let edit_plan_elapsed = clock.elapsed(edit_plan_start);

    let publish_start = clock.now();
    let expected = ExpectedTreeRoot {
        root_ref: Some(seed.mid_root.root.root_ref.clone()),
        generation: seed.mid_root.generation,
    };
    let pub_receipt = publish_edit(store, &seed.mid_shard_id, &expected, &update).expect("publish edit");
    assert_eq!(pub_receipt.status, PublicationStatus::Applied);
    let publish_elapsed = clock.elapsed(publish_start);

    // 3. Cold snapshot reload from redb + point-lookup latency.
    let updated_root = store.read_root(&seed.mid_shard_id).expect("read updated root").expect("updated root");
    assert_eq!(updated_root.generation, seed.mid_root.generation + 1);
    let load_start = clock.now();
    let loaded = load_snapshot(store, profile, updated_root.root).expect("load snapshot");
    let load_elapsed = clock.elapsed(load_start);
    let lookup_avg_us = measure_point_lookup_us(clock, profile, &loaded.snapshot, &seed, total_entries);

    let raw_payload_bytes = total_entries * (12 + PROFILE_VALUE_BYTES);
    eprintln!(
        "PROLLY_PROFILE_ROW label={label} entries={total_entries} shards={} \
         height={} blocks={} block_bytes={} raw_bytes={raw_payload_bytes} \
         overhead_x={:.2} seed_ms={:.2} plan_edit_ms={:.2} publish_edit_ms={:.2} \
         reload_shard_ms={:.2} point_lookup_us={:.2} edit_strategy={:?} staged_blocks={}",
        seed.shard_count,
        seed.max_height,
        seed.total_blocks,
        seed.total_bytes,
        seed.total_bytes as f64 / raw_payload_bytes as f64,
        seed.elapsed.as_secs_f64() * 1_000.0,
        edit_plan_elapsed.as_secs_f64() * 1_000.0,
        publish_elapsed.as_secs_f64() * 1_000.0,
        load_elapsed.as_secs_f64() * 1_000.0,
        lookup_avg_us,
        update.strategy,
        update.staged_blocks.len(),
    );
}

#[test]
fn tree_throughput_baseline_1k_4k_10k_100k() {
    let profile = standard_merkle_spec().expect("standard profile");
    assert_eq!(profile.limits.max_entries, 4_096);

    // Explicitly verify the upstream single-map ceiling at 10k entries.
    let over_cap: Vec<SemanticEntry> = (0..10_000).map(|i| make_entry(i, b'a')).collect();
    let cap_err = construct_index(&profile, &over_cap).expect_err("single map > 4096 must fail");
    assert!(cap_err.contains(&MerkleError::EntryLimitExceeded), "expected EntryLimitExceeded, got {cap_err:?}");
    eprintln!("PROLLY_NATIVE_MAX_ENTRIES={} (10k_single_map={:?})", profile.limits.max_entries, cap_err);

    let clock = cap_std::time::MonotonicClock::new(cap_std::ambient_authority());
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("tempdir");
    let root = molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone dir"));
    root.create_layout().expect("layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage");
    let mut store = LocalTreeBlockBackend::open(&storage).expect("open store");

    measure_partitioned(&clock, &mut store, &profile, "1k-native", 1_000);
    measure_partitioned(&clock, &mut store, &profile, "4k-cap", 4_096);
    measure_partitioned(&clock, &mut store, &profile, "10k-sharded", 10_000);
    measure_partitioned(&clock, &mut store, &profile, "100k-sharded", 100_000);
}

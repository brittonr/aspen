use super::super::*;

#[derive(Default)]
struct InMemoryPlaybackChunkStore {
    objects: std::cell::RefCell<OrderedMap<String, Vec<u8>>>,
}

impl InMemoryPlaybackChunkStore {
    fn read_object(&self, manifest_ref: &str) -> Result<Vec<u8>> {
        self.objects.borrow().get(manifest_ref).cloned().ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness(format!("missing manifest {manifest_ref}"))
        })
    }
}

impl PlaybackChunkStore for InMemoryPlaybackChunkStore {
    fn put_bytes(
        &self,
        _chunk_root: &Path,
        object_kind: &str,
        bytes: &[u8],
        chunk_size: u64,
    ) -> Result<PlaybackChunkPut> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(object_kind.as_bytes());
        hasher.update(&chunk_size.to_le_bytes());
        hasher.update(bytes);
        let manifest_ref = format!("blake3:{}", hasher.finalize().to_hex());
        self.objects.borrow_mut().insert(manifest_ref.clone(), bytes.to_vec());
        Ok(PlaybackChunkPut { manifest_ref })
    }

    fn range_read(
        &self,
        _chunk_root: &Path,
        manifest_ref: &str,
        offset: u64,
        length: u64,
    ) -> Result<PlaybackChunkRangeRead> {
        let bytes = self.read_object(manifest_ref)?;
        let start = usize::try_from(offset).unwrap_or(bytes.len()).min(bytes.len());
        let len = usize::try_from(length).unwrap_or(bytes.len());
        let end = start.saturating_add(len).min(bytes.len());
        let slice = bytes[start..end].to_vec();
        let receipt_value = record("chunk-range-read-receipt-v1", vec![
            string(manifest_ref),
            u64_value(offset),
            u64_value(slice.len() as u64),
        ]);
        Ok(PlaybackChunkRangeRead {
            bytes: slice,
            receipt_value,
        })
    }
}

#[test]
fn replay_snapshots_and_logs_are_manifest_backed_for_partial_debug_fetch() {
    let store = InMemoryPlaybackChunkStore::default();
    let root = Path::new("in-memory-replay-snapshot-manifests");
    let bundle = replay_snapshot_manifest_bundle_with(root, ReplayFixtureVariant::ChangedEffectResponse, &store)
        .expect("snapshot manifest bundle");
    assert!(bundle.bundle_ref.starts_with("blake3:"));
    assert!(bundle.effect_log_manifest_ref.starts_with("blake3:"));
    assert!(bundle.turn_journal_manifest_ref.starts_with("blake3:"));
    assert!(bundle.snapshot_manifest_ref.starts_with("blake3:"));
    let first_divergence_manifest_ref =
        bundle.first_divergence_manifest_ref.as_ref().expect("first divergence manifest ref");
    assert!(first_divergence_manifest_ref.starts_with("blake3:"));
    assert!(bundle.debug_range_receipt_ref.as_ref().expect("range receipt").starts_with("blake3:"));
    let effect_log_bytes = store.read_object(&bundle.effect_log_manifest_ref).expect("read effect log");
    assert!(parse_canonical_bytes(&effect_log_bytes).is_ok());
    let range = store.range_read(root, first_divergence_manifest_ref, 0, 16).expect("partial divergence range");
    assert_eq!(range.bytes.len(), 16);
    let text = to_text(&bundle.value).expect("render bundle");
    assert!(text.contains("partial-divergence-debug-fetch"));
}

#[test]
fn replay_index_combines_rollups_and_raw_receipts() {
    let pass = verify_fixture_value(ReplayFixtureVariant::Baseline).expect("pass replay");
    let deny = verify_fixture_value(ReplayFixtureVariant::ChangedOutput).expect("deny replay");
    let rollup = rollup_replay_receipts(&[ReplayRollupInput {
        expected_ref: Some(pass.receipt_ref.clone()),
        value: pass.value,
    }])
    .expect("rollup replay receipts");
    let index = index_replay_evidence(&[
        ReplayIndexInput {
            expected_ref: Some(rollup.rollup_ref.clone()),
            value: rollup.value,
        },
        ReplayIndexInput {
            expected_ref: Some(deny.receipt_ref.clone()),
            value: deny.value,
        },
    ])
    .expect("index replay evidence");
    assert_eq!(index.decision, "deny");
    assert_eq!(index.total_count, 2);
    assert_eq!(index.pass_count, 1);
    assert_eq!(index.deny_count, 1);
    assert_eq!(index.raw_receipt_count, 1);
    assert_eq!(index.rollup_count, 1);
    assert_eq!(index.index_ref, canonical_hash(&index.value).expect("index hash"));
    let text = to_text(&index.value).expect("render index");
    assert!(text.contains("deterministic-replay-index-v1"));
    assert!(text.contains("rollup-and-receipt-refs-verified"));
    assert!(text.contains("output"));
}

#[test]
fn replay_index_denies_mismatched_rollup_ref() {
    let pass = verify_fixture_value(ReplayFixtureVariant::Baseline).expect("pass replay");
    let rollup = rollup_replay_receipts(&[ReplayRollupInput {
        expected_ref: Some(pass.receipt_ref.clone()),
        value: pass.value,
    }])
    .expect("rollup replay receipts");
    let wrong_ref = canonical_hash(&record_fixture_value().expect("fixture").value).expect("fixture ref");
    let index = index_replay_evidence(&[ReplayIndexInput {
        expected_ref: Some(wrong_ref.clone()),
        value: rollup.value,
    }])
    .expect("index replay evidence");
    assert_eq!(index.decision, "deny");
    assert_eq!(index.total_count, 0);
    let text = to_text(&index.value).expect("render index");
    assert!(text.contains("replay index ref mismatch"));
    assert!(text.contains(&wrong_ref));
}

#[test]
fn deterministic_integration_gates_bind_recorded_replay_inputs() {
    for integration_kind in ["remote-sync", "storage", "job-dag", "upgrade"] {
        let receipt = deterministic_integration_receipt(&DeterministicIntegrationInput {
            integration_kind: integration_kind.to_string(),
            handler_profile_ref: DEFAULT_HANDLER_PROFILE_REF.to_string(),
            effect_log_ref: DEFAULT_SEED_REF.to_string(),
            snapshot_ref: DEFAULT_INITIAL_STATE_REF.to_string(),
            gate_ref: DEFAULT_ARTIFACT_REF.to_string(),
            admitted_live_effects: false,
        })
        .expect("integration receipt");
        assert_eq!(receipt.decision, "pass");
        assert_eq!(receipt.receipt_ref, canonical_hash(&receipt.value).expect("receipt ref"));
        let text = to_text(&receipt.value).expect("render integration receipt");
        assert!(text.contains(integration_kind));
        assert!(text.contains("handler-profile-bound"));
        assert!(text.contains("effect-log-bound"));
        assert!(text.contains("snapshot-bound"));
    }
    let denied = deterministic_integration_receipt(&DeterministicIntegrationInput {
        integration_kind: "remote-sync".to_string(),
        handler_profile_ref: DEFAULT_HANDLER_PROFILE_REF.to_string(),
        effect_log_ref: DEFAULT_SEED_REF.to_string(),
        snapshot_ref: DEFAULT_INITIAL_STATE_REF.to_string(),
        gate_ref: DEFAULT_ARTIFACT_REF.to_string(),
        admitted_live_effects: true,
    })
    .expect("integration denial");
    assert_eq!(denied.decision, "deny");
    assert!(to_text(&denied.value).expect("denial text").contains("no-live-effect-during-replay"));
}

use super::*;

struct MockMultiPeerTransport {
    peer_chunks: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<u8>>>,
    pushed: Vec<(String, String, Vec<u8>)>,
    pull_calls: Vec<(String, String)>,
}

impl MockMultiPeerTransport {
    fn new() -> Self {
        Self {
            peer_chunks: std::collections::BTreeMap::new(),
            pushed: Vec::new(),
            pull_calls: Vec::new(),
        }
    }

    fn insert_peer_chunk(&mut self, target: PeerChunkRef<'_>, bytes: Vec<u8>) {
        self.peer_chunks
            .entry(target.peer_id.to_owned())
            .or_default()
            .insert(target.chunk_ref.to_owned(), bytes);
    }
}

impl ChunkPeerTransport for MockMultiPeerTransport {
    fn pull_chunk(&mut self, target: PeerChunkRef<'_>) -> crate::failures::Result<Vec<u8>> {
        self.pull_calls.push((target.peer_id.to_owned(), target.chunk_ref.to_owned()));
        self.peer_chunks
            .get(target.peer_id)
            .and_then(|chunks| chunks.get(target.chunk_ref))
            .cloned()
            .ok_or_else(|| {
                crate::failures::Failure::invalid_harness(format!(
                    "peer {} lacks chunk {}",
                    target.peer_id, target.chunk_ref
                ))
            })
    }

    fn push_chunk(&mut self, target: PeerChunkRef<'_>, bytes: &[u8]) -> crate::failures::Result<()> {
        self.pushed.push((target.peer_id.to_owned(), target.chunk_ref.to_owned(), bytes.to_vec()));
        Ok(())
    }
}

fn chunk(data: &[u8]) -> (ChunkDescriptor, Vec<u8>) {
    let bytes = data.to_vec();
    let chunk_ref = crate::codec::content_ref_from_bytes(&bytes);
    (
        ChunkDescriptor {
            chunk_ref,
            expected_bytes: bytes.len() as u64,
        },
        bytes,
    )
}

#[test]
fn multi_peer_pull_deduplicates_present_chunks_verifies_blake3_and_fails_over_from_corrupt_peer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = crate::blocks::PersistentBlobStore::open_with_max_bytes(dir.path(), 128).expect("open store");

    let (d1, b1) = chunk(b"chunk-one-already-local");
    let (d2, b2) = chunk(b"chunk-two-from-healthy-peer");
    let (d3, b3) = chunk(b"chunk-three-failover-target");

    // Pre-seed chunk 1 locally so it must be deduplicated (never pulled over network).
    store.put_verified(Some(&d1.chunk_ref), &b1).expect("seed d1");

    let mut transport = MockMultiPeerTransport::new();
    // peer-a serves CORRUPTED bytes for d3 and valid bytes for d2.
    transport.insert_peer_chunk(
        PeerChunkRef {
            peer_id: "peer-a",
            chunk_ref: &d2.chunk_ref,
        },
        b2.clone(),
    );
    transport.insert_peer_chunk(
        PeerChunkRef {
            peer_id: "peer-a",
            chunk_ref: &d3.chunk_ref,
        },
        vec![0xFF; b3.len()],
    );
    // peer-b serves valid bytes for d2 and d3.
    transport.insert_peer_chunk(
        PeerChunkRef {
            peer_id: "peer-b",
            chunk_ref: &d2.chunk_ref,
        },
        b2.clone(),
    );
    transport.insert_peer_chunk(
        PeerChunkRef {
            peer_id: "peer-b",
            chunk_ref: &d3.chunk_ref,
        },
        b3.clone(),
    );

    let inventories = vec![
        PeerChunkInventory {
            peer_id: "peer-a".to_owned(),
            available_chunks: [d1.chunk_ref.clone(), d2.chunk_ref.clone(), d3.chunk_ref.clone()].into_iter().collect(),
        },
        PeerChunkInventory {
            peer_id: "peer-b".to_owned(),
            available_chunks: [d2.chunk_ref.clone(), d3.chunk_ref.clone()].into_iter().collect(),
        },
    ];

    let runner = VerifiedTransferExecutor;
    let report = runner
        .run_pull(
            &store,
            TransferPlanConfig {
                max_chunk_bytes: 128,
                ..TransferPlanConfig::default()
            },
            &[d1.clone(), d2.clone(), d3.clone()],
            &inventories,
            &mut transport,
        )
        .expect("multi-peer pull should succeed via failover");

    assert_eq!(report.deduplicated_chunks, [d1.chunk_ref.clone()].into_iter().collect());
    assert_eq!(report.committed_chunks, [d2.chunk_ref.clone(), d3.chunk_ref.clone()].into_iter().collect());
    assert!(
        transport.pull_calls.iter().all(|(_, cref)| cref != &d1.chunk_ref),
        "already-present chunk d1 must never be pulled over the network"
    );
    assert_eq!(store.get_verified(&d2.chunk_ref, Some(d2.expected_bytes)).expect("read d2"), b2);
    assert_eq!(store.get_verified(&d3.chunk_ref, Some(d3.expected_bytes)).expect("read d3"), b3);

    // If ALL peers return corrupted bytes, pull must fail closed and leave store clean.
    let (d4, b4) = chunk(b"chunk-four-all-corrupt");
    let mut bad_transport = MockMultiPeerTransport::new();
    bad_transport.insert_peer_chunk(
        PeerChunkRef {
            peer_id: "peer-a",
            chunk_ref: &d4.chunk_ref,
        },
        vec![0x00; b4.len()],
    );
    let bad_inv = vec![PeerChunkInventory {
        peer_id: "peer-a".to_owned(),
        available_chunks: [d4.chunk_ref.clone()].into_iter().collect(),
    }];
    let err = runner
        .run_pull(&store, TransferPlanConfig::default(), std::slice::from_ref(&d4), &bad_inv, &mut bad_transport)
        .expect_err("all-corrupt pull must fail closed");
    assert!(err.to_string().contains("DigestMismatch"), "unexpected error: {err}");
    assert!(!store.contains_verified(&d4.chunk_ref).expect("contains d4"), "corrupt chunk must not commit");
}

#[test]
fn push_deduplicates_remote_peers_and_receiver_rejects_corrupt_oversized_unexpected_and_duplicate_chunks() {
    let src_dir = tempfile::tempdir().expect("src tempdir");
    let dst_dir = tempfile::tempdir().expect("dst tempdir");
    let src_store = crate::blocks::PersistentBlobStore::open_with_max_bytes(src_dir.path(), 64).expect("open src");
    let dst_store = crate::blocks::PersistentBlobStore::open_with_max_bytes(dst_dir.path(), 64).expect("open dst");

    let (d1, b1) = chunk(b"push-chunk-1");
    let (d2, b2) = chunk(b"push-chunk-2");
    src_store.put_verified(Some(&d1.chunk_ref), &b1).expect("put d1");
    src_store.put_verified(Some(&d2.chunk_ref), &b2).expect("put d2");

    // peer-1 already has d1; peer-2 has neither.
    let target_inventories = vec![
        PeerChunkInventory {
            peer_id: "peer-1".to_owned(),
            available_chunks: [d1.chunk_ref.clone()].into_iter().collect(),
        },
        PeerChunkInventory {
            peer_id: "peer-2".to_owned(),
            available_chunks: std::collections::BTreeSet::new(),
        },
    ];

    let cfg = TransferPlanConfig {
        max_chunk_bytes: 64,
        ..TransferPlanConfig::default()
    };
    let runner = VerifiedTransferExecutor;
    let mut transport = MockMultiPeerTransport::new();
    let push_report = runner
        .run_push(&src_store, cfg, &[d1.clone(), d2.clone()], &target_inventories, &mut transport)
        .expect("push succeeds");
    assert_eq!(push_report.peer_assignments.get("peer-1"), Some(&vec![d2.chunk_ref.clone()]));
    assert_eq!(push_report.peer_assignments.get("peer-2"), Some(&vec![d1.chunk_ref.clone(), d2.chunk_ref.clone()]));

    // Receiver-side push state machine & verified ingest gate:
    let mut rx_state = TransferPlanTracker::plan(
        TransferDirection::Push,
        cfg,
        &[d1.clone(), d2.clone()],
        &std::collections::BTreeSet::new(),
        &[],
    )
    .expect("rx plan");

    let mut ingest = |chunk_ref: &str, payload: &[u8]| {
        runner.ingest_pushed_chunk(
            &mut rx_state,
            &dst_store,
            PeerChunkRef {
                peer_id: "peer-src",
                chunk_ref,
            },
            payload,
        )
    };

    // 1. Reject unexpected chunk ref.
    let (unexpected, unexpected_bytes) = chunk(b"unexpected-chunk");
    assert!(ingest(&unexpected.chunk_ref, &unexpected_bytes).is_err());
    assert!(!dst_store.contains_verified(&unexpected.chunk_ref).expect("unexpected absent"));

    // 2. Reject path traversal chunk ref.
    assert!(ingest("../escape", b"evil").is_err());

    // 3. Reject oversized payload.
    assert!(ingest(&d1.chunk_ref, &[0xAB; 65]).is_err());

    // 4. Reject corrupted BLAKE3 payload of exact expected length.
    let mut bad_b1 = b1.clone();
    bad_b1[0] ^= 0xFF;
    assert!(ingest(&d1.chunk_ref, &bad_b1).is_err());
    assert!(!dst_store.contains_verified(&d1.chunk_ref).expect("corrupt not persisted"));

    // 5. Admit valid d1, then reject duplicate push of already-committed d1!
    let committed = ingest(&d1.chunk_ref, &b1).expect("valid d1 commits");
    assert_eq!(committed, TransferDecision::CommitChunk {
        chunk_ref: d1.chunk_ref.clone(),
        from_peer: "peer-src".to_owned(),
    });
    assert!(ingest(&d1.chunk_ref, &b1).is_err(), "duplicate push of already-committed chunk must fail closed");

    // 6. Admit valid d2 -> transfer complete!
    let _ = ingest(&d2.chunk_ref, &b2).expect("valid d2 commits");
    assert_eq!(rx_state.rejections().len(), 5);
    assert!(rx_state.is_complete());
    assert_eq!(dst_store.get_verified(&d1.chunk_ref, Some(d1.expected_bytes)).expect("dst d1"), b1);
    assert_eq!(dst_store.get_verified(&d2.chunk_ref, Some(d2.expected_bytes)).expect("dst d2"), b2);
}

#[test]
fn storage_write_failure_leaves_tracker_uncommitted_and_retryable() {
    let tiny_dir = tempfile::tempdir().expect("tiny tempdir");
    let ok_dir = tempfile::tempdir().expect("ok tempdir");
    let tiny_store =
        crate::blocks::PersistentBlobStore::open_with_max_bytes(tiny_dir.path(), 8).expect("open tiny store");
    let ok_store = crate::blocks::PersistentBlobStore::open_with_max_bytes(ok_dir.path(), 64).expect("open ok store");
    let (d1, b1) = chunk(b"sixteen-byte-ok!");
    let cfg = TransferPlanConfig {
        max_chunk_bytes: 64,
        ..TransferPlanConfig::default()
    };
    let mut rx_state = TransferPlanTracker::plan(
        TransferDirection::Push,
        cfg,
        std::slice::from_ref(&d1),
        &std::collections::BTreeSet::new(),
        &[],
    )
    .expect("plan");
    let runner = VerifiedTransferExecutor;
    let target = PeerChunkRef {
        peer_id: "peer-src",
        chunk_ref: &d1.chunk_ref,
    };
    let err = runner
        .ingest_pushed_chunk(&mut rx_state, &tiny_store, target, &b1)
        .expect_err("storage bound failure");
    assert!(err.to_string().contains("exceeds bound"), "unexpected err: {err}");
    assert!(rx_state.committed().is_empty(), "failed persistence must NOT mark chunk committed");
    assert!(!rx_state.is_complete(), "coordinator must remain incomplete after storage failure");
    assert_eq!(rx_state.missing_chunks(), vec![d1.chunk_ref.clone()]);
    let decision = runner.ingest_pushed_chunk(&mut rx_state, &ok_store, target, &b1).expect("retry must succeed");
    assert_eq!(decision, TransferDecision::CommitChunk {
        chunk_ref: d1.chunk_ref.clone(),
        from_peer: "peer-src".to_owned(),
    });
    assert!(rx_state.is_complete());
    assert_eq!(ok_store.get_verified(&d1.chunk_ref, Some(d1.expected_bytes)).expect("ok read"), b1);
}

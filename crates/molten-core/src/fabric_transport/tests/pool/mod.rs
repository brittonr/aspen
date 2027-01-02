//! Unit tests for `molten-iroh-mesh-pool-v2` pure-core laws.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[cfg(feature = "std")]
mod props;

struct BoundsSpec {
    max_peers: u32,
    bidi: u32,
    uni: u32,
    inflight: u32,
}

fn mesh_bounds(spec: BoundsSpec) -> MeshPoolBounds {
    MeshPoolBounds {
        capacity: PeerPoolCapacity::new(spec.max_peers).expect("valid capacity"),
        stream_budget: StreamBudget {
            max_bidi_streams: BidiStreamLimit::new(spec.bidi).expect("valid bidi"),
            max_uni_streams: UniStreamLimit::new(spec.uni).expect("valid uni"),
            max_inflight_frames: InflightFrameLimit::new(spec.inflight).expect("valid inflight"),
        },
        max_frame_bytes: MeshFrameBytes::new(FRAME_LIMIT).expect("valid frame bytes"),
        idle_timeout_ms: MeshDurationMs::new(5_000).expect("valid idle timeout"),
        total_timeout_ms: MeshDurationMs::new(30_000).expect("valid total timeout"),
    }
}

fn conn_key(peer: &str, generation: u64) -> PoolConnectionKey {
    PoolConnectionKey {
        endpoint_id: MeshEndpointId::new(peer).expect("endpoint id"),
        alpn: MeshAlpn::mesh_pool_v2(),
        generation: MeshGeneration::new(generation).expect("generation"),
    }
}

fn mesh_profile() -> TransportProfile {
    let mut prof = profile(TransportAdapterKind::IrohLive, false);
    prof.profile_id = MESH_POOL_PROFILE_ID.to_string();
    prof.limits.max_sessions = 16;
    prof.limits.max_streams_per_session = 16;
    prof
}

fn mesh_descriptor(generation: u64) -> ProtocolDescriptor {
    let mut desc = descriptor(generation, false);
    desc.alpn = MESH_POOL_V2_ALPN.to_string();
    desc.protocol_id = "mesh-pool-v2".to_string();
    desc.version = "v2".to_string();
    desc
}

#[test]
fn mesh_rejects_zero_and_overbound_newtypes_and_mixed_profiles() {
    assert_eq!(PeerPoolCapacity::new(0), Err(MeshPoolIssue::ZeroBound("peer-pool-capacity")));
    assert!(matches!(
        PeerPoolCapacity::new(MAX_PEER_POOL_CAPACITY + 1),
        Err(MeshPoolIssue::BoundExceeded { .. })
    ));
    assert_eq!(MeshGeneration::new(0), Err(MeshPoolIssue::ZeroBound("generation")));
    assert_eq!(MeshStreamId::new(0), Err(MeshPoolIssue::ZeroBound("stream-id")));

    let digest = AckDigest::from_payload(b"mesh-pool-payload");
    assert_eq!(AckDigest::from_blake3_ref(&digest.to_blake3_ref()), Ok(digest));
    assert_eq!(AckDigest::from_blake3_ref("blake3:not-hex"), Err(MeshPoolIssue::InvalidDigest));

    let bounds = mesh_bounds(BoundsSpec {
        max_peers: 4,
        bidi: 4,
        uni: 2,
        inflight: 8,
    });
    let valid_profile = mesh_profile();
    let valid_desc = mesh_descriptor(1);
    assert_eq!(validate_mesh_pool_profile(&valid_profile, &valid_desc, &bounds), Ok(()));
    assert_eq!(
        validate_mesh_pool_profile(&valid_profile, &descriptor(1, false), &bounds),
        Err(MeshPoolIssue::MixedProfileRejected)
    );

    let mut direct_profile = valid_profile;
    direct_profile.profile_id = DIRECT_LAN_STREAM_PROFILE.to_string();
    assert_eq!(
        validate_mesh_pool_profile(&direct_profile, &valid_desc, &bounds),
        Err(MeshPoolIssue::MixedProfileRejected)
    );

    let gen1 = MeshGeneration::new(1).expect("gen1");
    let legacy_handshake = MeshPeerHandshake {
        profile_id: MESH_POOL_PROFILE_ID.to_string(),
        endpoint_id: MeshEndpointId::new("iroh:peerA").expect("peer"),
        alpn: MeshAlpn::new(LEGACY_ECHO_ALPN).expect("legacy alpn"),
        generation: gen1,
        completion: HandshakeCompletion::FullHandshakeEstablished,
        peer_authority: admitted_peer(),
    };
    assert_eq!(admit_mesh_pool_peer(&legacy_handshake, gen1), Err(MeshPoolIssue::MixedProfileRejected));
    let zero_rtt = MeshPeerHandshake {
        alpn: MeshAlpn::mesh_pool_v2(),
        completion: HandshakeCompletion::EarlyDataZeroRtt,
        ..legacy_handshake
    };
    assert_eq!(admit_mesh_pool_peer(&zero_rtt, gen1), Err(MeshPoolIssue::EarlyDataDenied));
}

#[test]
fn mesh_reuses_connection_evicts_oldest_idle_and_fences_generations() {
    let gen1 = MeshGeneration::new(1).expect("gen1");
    let gen2 = MeshGeneration::new(2).expect("gen2");
    let state = MeshPoolState::new(
        mesh_bounds(BoundsSpec {
            max_peers: 2,
            bidi: 2,
            uni: 1,
            inflight: 8,
        }),
        gen1,
    );
    let key_a = conn_key("iroh:peerA", 1);
    let key_b = conn_key("iroh:peerB", 1);
    let key_c = conn_key("iroh:peerC", 1);

    let open_a = acquire_pooled_connection(&state, &PoolAcquireRequest {
        key: key_a.clone(),
        now_ms: MeshTickMs::new(100),
    })
    .expect("open A");
    let reuse_a = acquire_pooled_connection(&open_a.next_state, &PoolAcquireRequest {
        key: key_a.clone(),
        now_ms: MeshTickMs::new(150),
    })
    .expect("reuse A");
    assert_eq!(reuse_a.disposition, ConnectionDisposition::Reused);

    let open_b = acquire_pooled_connection(&reuse_a.next_state, &PoolAcquireRequest {
        key: key_b.clone(),
        now_ms: MeshTickMs::new(120),
    })
    .expect("open B");
    let busy_a =
        reserve_pool_stream(&open_b.next_state, &key_a, MeshStreamKind::BidirectionalRequest, MeshTickMs::new(160))
            .expect("reserve A");
    let busy_both = reserve_pool_stream(&busy_a, &key_b, MeshStreamKind::BidirectionalRequest, MeshTickMs::new(170))
        .expect("reserve B");
    assert_eq!(
        acquire_pooled_connection(&busy_both, &PoolAcquireRequest {
            key: key_c.clone(),
            now_ms: MeshTickMs::new(180),
        }),
        Err(MeshPoolIssue::PoolCapacityExhausted)
    );

    let idle_b = release_pool_stream(&busy_both, &key_b, MeshStreamKind::BidirectionalRequest).expect("release B");
    let open_c = acquire_pooled_connection(&idle_b, &PoolAcquireRequest {
        key: key_c.clone(),
        now_ms: MeshTickMs::new(190),
    })
    .expect("evict B for C");
    assert_eq!(open_c.disposition, ConnectionDisposition::OpenedAfterEviction { evicted_key: key_b });

    let rotated = rotate_pool_generation(&open_c.next_state, gen2).expect("rotate gen2");
    assert_eq!(rotated.closed_idle_keys, vec![key_c]);
    assert_eq!(rotated.draining_keys, vec![key_a.clone()]);
    assert!(matches!(
        acquire_pooled_connection(&rotated.next_state, &PoolAcquireRequest {
            key: key_a.clone(),
            now_ms: MeshTickMs::new(200),
        }),
        Err(MeshPoolIssue::StaleGeneration { active: 2, observed: 1 })
    ));

    let reaped = release_pool_stream(&rotated.next_state, &key_a, MeshStreamKind::BidirectionalRequest)
        .expect("reap draining A");
    assert!(reaped.connections.is_empty());
    assert_eq!(reaped.drained_count, 2);
}

#[test]
fn sibling_cancellation_isolates_healthy_stream_and_preserves_uncertainty() {
    let s1 = MeshStreamId::new(1).expect("s1");
    let s2 = MeshStreamId::new(2).expect("s2");
    let seq = MeshFrameSequence::new(7);
    let digest = AckDigest::from_payload(b"raft-append-entry");

    let tracker = MultiplexAckTracker::new(InflightFrameLimit::new(4).expect("limit"));
    let tracker = register_pending_frame(&tracker, PendingFrameSubmission {
        stream_id: s1,
        sequence: seq,
        payload_blake3: digest,
        progress: SubmissionProgress::Submitted,
    })
    .expect("reg s1");
    let tracker = register_pending_frame(&tracker, PendingFrameSubmission {
        stream_id: s2,
        sequence: seq,
        payload_blake3: digest,
        progress: SubmissionProgress::Submitted,
    })
    .expect("reg s2");

    let cancelled = resolve_stream_observation(&tracker, s1, &FrameAckObservation::StreamCancelled).expect("cancel s1");
    assert_eq!(cancelled.verdict.outcome, DeliveryOutcome::Uncertain);
    assert_eq!(cancelled.verdict.retry, RetryDisposition::UnsafeWithoutReconciliation);
    assert_eq!(cancelled.next_tracker.pending.len(), 1);

    let delivered = resolve_stream_observation(
        &cancelled.next_tracker,
        s2,
        &FrameAckObservation::AckReceived(CompactFrameAck {
            stream_id: s2,
            sequence: seq,
            payload_blake3: digest,
        }),
    )
    .expect("deliver s2");
    assert_eq!(delivered.verdict.outcome, DeliveryOutcome::Delivered);
    assert_eq!(delivered.verdict.boundary, Some(AckBoundaryClaim::TransportWriteOnly));
    assert!(!AckBoundaryClaim::TransportWriteOnly.is_durable_application_commit());
}

#[test]
fn post_submission_ack_anomalies_are_uncertain_and_heartbeats_never_count_for_quorum() {
    let s1 = MeshStreamId::new(1).expect("s1");
    let s2 = MeshStreamId::new(2).expect("s2");
    let seq = MeshFrameSequence::new(7);
    let digest = AckDigest::from_payload(b"raft-append-entry");
    let wrong_digest = AckDigest::from_payload(b"tampered");
    let submitted = PendingFrameSubmission {
        stream_id: s1,
        sequence: seq,
        payload_blake3: digest,
        progress: SubmissionProgress::Submitted,
    };

    for observation in [
        FrameAckObservation::AckTimedOut,
        FrameAckObservation::StreamReset,
        FrameAckObservation::ConnectionClosed,
        FrameAckObservation::PeerRevokedMidFlight,
        FrameAckObservation::AckReceived(CompactFrameAck {
            stream_id: s2,
            sequence: seq,
            payload_blake3: digest,
        }),
        FrameAckObservation::AckReceived(CompactFrameAck {
            stream_id: s1,
            sequence: MeshFrameSequence::new(8),
            payload_blake3: digest,
        }),
        FrameAckObservation::AckReceived(CompactFrameAck {
            stream_id: s1,
            sequence: seq,
            payload_blake3: wrong_digest,
        }),
    ] {
        let verdict = classify_compact_ack(&submitted, &observation);
        assert_eq!(verdict.outcome, DeliveryOutcome::Uncertain);
        assert_eq!(verdict.retry, RetryDisposition::UnsafeWithoutReconciliation);
        assert_eq!(verdict.boundary, None);
    }

    for role in [
        ConsensusQuorumRole::RaftVote,
        ConsensusQuorumRole::RaftAppendEntries,
        ConsensusQuorumRole::RaftInstallSnapshot,
        ConsensusQuorumRole::ReadIndexProbe,
    ] {
        let verdict = evaluate_stream_quorum_eligibility(MeshStreamKind::UnidirectionalHeartbeat, role);
        assert_eq!(verdict, QuorumCreditVerdict::ProhibitedAdvisoryOnly);
        assert!(!verdict.is_quorum_ack_credit());
        assert!(!verdict.can_carry_consensus_reply());
    }
}

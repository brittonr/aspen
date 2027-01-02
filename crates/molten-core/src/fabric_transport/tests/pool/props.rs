//! Bounded Hegel properties for `molten-iroh-mesh-pool-v2`.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const POOL_PEERS: [&str; 5] = ["iroh:peer0", "iroh:peer1", "iroh:peer2", "iroh:peer3", "iroh:peer4"];

fn draw_peer_key(tc: &hegel::TestCase, generation: MeshGeneration) -> PoolConnectionKey {
    let idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(POOL_PEERS.len() - 1));
    PoolConnectionKey {
        endpoint_id: MeshEndpointId::new(POOL_PEERS[idx]).expect("peer id"),
        alpn: MeshAlpn::mesh_pool_v2(),
        generation,
    }
}

fn step_mesh_action(tc: &hegel::TestCase, state: MeshPoolState, now_ms: u64) -> MeshPoolState {
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4)) {
        0 => {
            let is_stale_generation = state.active_generation.get() > 1 && tc.draw(hegel::generators::booleans());
            let generation = if is_stale_generation {
                MeshGeneration::new(state.active_generation.get() - 1).expect("stale")
            } else {
                state.active_generation
            };
            let result = acquire_pooled_connection(&state, &PoolAcquireRequest {
                key: draw_peer_key(tc, generation),
                now_ms: MeshTickMs::new(now_ms),
            });
            if is_stale_generation {
                assert!(matches!(result, Err(MeshPoolIssue::StaleGeneration { .. })));
                state
            } else if let Ok(outcome) = result {
                if let ConnectionDisposition::OpenedAfterEviction { evicted_key } = &outcome.disposition {
                    let prior = state.connections.get(evicted_key).expect("evicted existed");
                    assert!(prior.is_idle(), "busy connection must never be evicted");
                }
                outcome.next_state
            } else {
                state
            }
        }
        1 => {
            let kind = if tc.draw(hegel::generators::booleans()) {
                MeshStreamKind::BidirectionalRequest
            } else {
                MeshStreamKind::UnidirectionalHeartbeat
            };
            reserve_pool_stream(&state, &draw_peer_key(tc, state.active_generation), kind, MeshTickMs::new(now_ms))
                .unwrap_or(state)
        }
        2 => {
            let Some((key, conn)) = state.connections.iter().next().map(|(k, c)| (k.clone(), c.clone())) else {
                return state;
            };
            let kind = if conn.active_bidi_streams > 0 {
                MeshStreamKind::BidirectionalRequest
            } else {
                MeshStreamKind::UnidirectionalHeartbeat
            };
            release_pool_stream(&state, &key, kind).unwrap_or(state)
        }
        3 => {
            let next_gen = MeshGeneration::new(state.active_generation.get() + 1).expect("next gen");
            rotate_pool_generation(&state, next_gen).expect("rotate").next_state
        }
        _ => {
            let swept = evict_expired_idle_connections(&state, MeshTickMs::new(now_ms)).expect("sweep");
            for key in &swept.evicted_keys {
                let prior = state.connections.get(key).expect("swept existed");
                assert!(prior.is_idle(), "idle sweep must never evict busy connection");
            }
            swept.next_state
        }
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_mesh_pool_eviction_and_generation_fencing(tc: hegel::TestCase) {
    let max_peers = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(4));
    let max_bidi = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(3));
    let max_uni = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(2));
    let mut state = MeshPoolState::new(
        mesh_bounds(BoundsSpec {
            max_peers,
            bidi: max_bidi,
            uni: max_uni,
            inflight: 8,
        }),
        MeshGeneration::new(1).expect("gen1"),
    );
    let steps = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(24));
    let mut now_ms = 10_u64;

    for _ in 0..steps {
        now_ms += tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(40));
        state = step_mesh_action(&tc, state, now_ms);
        assert!(state.connections.len() <= usize::try_from(max_peers).expect("cap"));
        for conn in state.connections.values() {
            assert!(conn.active_bidi_streams <= max_bidi);
            assert!(conn.active_uni_streams <= max_uni);
            if matches!(conn.phase, PooledConnectionPhase::Active) {
                assert_eq!(conn.key.generation, state.active_generation);
            } else {
                assert!(!conn.is_idle(), "idle draining connections must be reaped");
            }
        }
    }
}

fn draw_ack_observation(tc: &hegel::TestCase, sequence: MeshFrameSequence, digest: AckDigest) -> FrameAckObservation {
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(5)) {
        0 => {
            let ack_stream =
                MeshStreamId::new(tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(16)))
                    .expect("ack stream");
            let ack_seq = if tc.draw(hegel::generators::booleans()) {
                sequence
            } else {
                MeshFrameSequence::new(sequence.get().wrapping_add(1))
            };
            let ack_digest = if tc.draw(hegel::generators::booleans()) {
                digest
            } else {
                AckDigest::from_payload(b"different-payload-bytes")
            };
            FrameAckObservation::AckReceived(CompactFrameAck {
                stream_id: ack_stream,
                sequence: ack_seq,
                payload_blake3: ack_digest,
            })
        }
        1 => FrameAckObservation::AckTimedOut,
        2 => FrameAckObservation::StreamReset,
        3 => FrameAckObservation::StreamCancelled,
        4 => FrameAckObservation::ConnectionClosed,
        _ => FrameAckObservation::PeerRevokedMidFlight,
    }
}

#[hegel::test(test_cases = 150, derandomize = true, database = None)]
fn hegel_mesh_pool_compact_ack_uncertainty_and_heartbeat_non_quorum(tc: hegel::TestCase) {
    let stream_id =
        MeshStreamId::new(tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(16))).expect("stream id");
    let sequence = MeshFrameSequence::new(tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(32)));
    let payload = tc.draw(hegel::generators::binary().max_size(32));
    let digest = AckDigest::from_payload(&payload);
    let progress = match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(2)) {
        0 => SubmissionProgress::PreSubmit,
        1 => SubmissionProgress::OpenStarted,
        _ => SubmissionProgress::Submitted,
    };
    let pending = PendingFrameSubmission {
        stream_id,
        sequence,
        payload_blake3: digest,
        progress,
    };
    let observation = draw_ack_observation(&tc, sequence, digest);
    let verdict = classify_compact_ack(&pending, &observation);

    match (progress, observation) {
        (SubmissionProgress::Submitted, FrameAckObservation::AckReceived(ack))
            if ack.stream_id == stream_id && ack.sequence == sequence && ack.payload_blake3 == digest =>
        {
            assert_eq!(verdict.outcome, DeliveryOutcome::Delivered);
            assert_eq!(verdict.boundary, Some(AckBoundaryClaim::TransportWriteOnly));
            assert!(!AckBoundaryClaim::TransportWriteOnly.is_durable_application_commit());
        }
        (SubmissionProgress::PreSubmit, FrameAckObservation::AckReceived(_)) => {
            assert_eq!(verdict.outcome, DeliveryOutcome::Uncertain);
        }
        (SubmissionProgress::PreSubmit, _) => {
            assert_eq!(verdict.outcome, DeliveryOutcome::NotDelivered);
        }
        (SubmissionProgress::OpenStarted | SubmissionProgress::Submitted, _) => {
            assert_eq!(verdict.outcome, DeliveryOutcome::Uncertain);
            assert_eq!(verdict.retry, RetryDisposition::UnsafeWithoutReconciliation);
            assert_eq!(verdict.boundary, None);
        }
    }

    let role = match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(3)) {
        0 => ConsensusQuorumRole::RaftVote,
        1 => ConsensusQuorumRole::RaftAppendEntries,
        2 => ConsensusQuorumRole::RaftInstallSnapshot,
        _ => ConsensusQuorumRole::ReadIndexProbe,
    };
    let hb = evaluate_stream_quorum_eligibility(MeshStreamKind::UnidirectionalHeartbeat, role);
    assert_eq!(hb, QuorumCreditVerdict::ProhibitedAdvisoryOnly);
    assert!(!hb.is_quorum_ack_credit());
    assert!(!hb.can_carry_consensus_reply());
}

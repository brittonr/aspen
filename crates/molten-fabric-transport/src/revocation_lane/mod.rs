//! `<100 ms` priority revocation lane on `molten/observe/1` wired directly into
//! [`IrohPeerMesh`] (`molten/mesh-pool/2`) stream owners and
//! `molten-dataspace-core::continuity::ContinuityReplica`.
//!
//! Publishing a canonical packed Preserves revocation event immediately preempts normal telemetry,
//! fences and closes active `IrohPeerMesh` QUIC connections (`mesh.revoke_peer`), retracts bound
//! Continuity dataspace assertions (`retract_authority_loss`), records real wall-clock propagation
//! telemetry (`<100 ms` SLO), and denies post-revocation reconnects even before the original lease
//! expiry tick.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]

const PRIORITY_LANE_CHANNEL_CAPACITY: usize = 256;

/// Monotonic millisecond clock port injected into priority revocation publishing and enforcement
/// so `<100 ms` propagation latency telemetry avoids ambient clocks in library logic.
pub trait RevocationClockPort: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// Canonical packed Preserves revocation frame broadcast over the priority `molten/observe/1`
/// channel along with its injected monotonic publish timestamp (in ms) for `<100 ms` telemetry.
#[derive(Debug, Clone)]
pub struct BroadcastPriorityRevocationFrame {
    pub wire_bytes: Vec<u8>,
    pub event_ref: String,
    pub published_at_ms: u64,
}

/// Typed fail-closed errors returned by [`MeshPriorityRevocationCoordinator`].
#[derive(Debug)]
#[octet::sealed_enum]
pub enum RevocationLaneError {
    Codec(molten_transport_fabric::revocation::PriorityRevocationCodecError),
    HostLane(molten_node_host::observability::PriorityRevocationLaneError),
    Transport(crate::mesh_shell::FrameError),
    ChannelClosed,
    ChannelLagged { skipped: u64 },
    SloExceeded { observed_ms: u64, limit_ms: u64 },
}

impl core::fmt::Display for RevocationLaneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Codec(err) => write!(f, "priority revocation codec error: {err}"),
            Self::HostLane(err) => write!(f, "priority revocation host lane error: {err}"),
            Self::Transport(err) => write!(f, "IrohPeerMesh revocation fence error: {err:?}"),
            Self::ChannelClosed => f.write_str("priority revocation observe lane channel closed"),
            Self::ChannelLagged { skipped } => {
                write!(f, "priority revocation subscriber lagged by {skipped} frames")
            }
            Self::SloExceeded { observed_ms, limit_ms } => {
                write!(f, "priority revocation enforcement latency {observed_ms}ms exceeded <{limit_ms}ms SLO")
            }
        }
    }
}

impl core::error::Error for RevocationLaneError {}

/// Live async priority revocation publisher on `molten/observe/1` fanning out canonical packed
/// Preserves revocation frames to connected `IrohPeerMesh` stream owners and Continuity dataspace
/// replicas.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]
#[derive(Debug, Clone)]
pub struct ObservePriorityRevocationPublisher {
    tx: tokio::sync::broadcast::Sender<BroadcastPriorityRevocationFrame>,
}

impl Default for ObservePriorityRevocationPublisher {
    fn default() -> Self {
        Self::new()
    }
}

impl ObservePriorityRevocationPublisher {
    #[must_use]
    pub fn new() -> Self {
        let (tx, _) = tokio::sync::broadcast::channel(PRIORITY_LANE_CHANNEL_CAPACITY);
        Self { tx }
    }

    #[must_use]
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<BroadcastPriorityRevocationFrame> {
        self.tx.subscribe()
    }

    /// Encode `directive` into strict canonical packed Preserves bytes and broadcast it on the
    /// priority `molten/observe/1` lane, recording `clock.now_ms()` for `<100 ms` enforcement
    /// telemetry.
    ///
    /// # Errors
    /// Returns [`RevocationLaneError::Codec`] if the directive is malformed.
    // r[impl molten.authority.midstream_observe_revocation]
    pub fn publish_revocation(
        &self,
        directive: &molten_node_host::observability::PriorityRevocationDirective,
        clock: &dyn RevocationClockPort,
    ) -> Result<String, RevocationLaneError> {
        let (wire_bytes, event_ref) =
            molten_transport_fabric::revocation::encode_priority_revocation_directive(directive)
                .map_err(RevocationLaneError::Codec)?;
        let frame = BroadcastPriorityRevocationFrame {
            wire_bytes,
            event_ref: event_ref.clone(),
            published_at_ms: clock.now_ms(),
        };
        let _receivers = self.tx.send(frame);
        Ok(event_ref)
    }
}

/// Per-peer enforcement controller binding a local [`ObservePriorityRevocationLane`] to live
/// [`IrohPeerMesh`] stream owners and [`ContinuityReplica`] facets.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]
#[derive(Debug)]
pub struct MeshPriorityRevocationEnforcer {
    host_lane: molten_node_host::observability::ObservePriorityRevocationLane,
    rx: tokio::sync::broadcast::Receiver<BroadcastPriorityRevocationFrame>,
}

impl MeshPriorityRevocationEnforcer {
    #[must_use]
    pub fn attach(
        fence: molten_node_host::observability::ObserveGrantFence,
        publisher: &ObservePriorityRevocationPublisher,
    ) -> Self {
        Self {
            host_lane: molten_node_host::observability::ObservePriorityRevocationLane::new(fence),
            rx: publisher.subscribe(),
        }
    }

    #[must_use]
    pub const fn host_lane(&self) -> &molten_node_host::observability::ObservePriorityRevocationLane {
        &self.host_lane
    }

    /// Gate a peer's stream/reconnect admission against the live revocation denylist BEFORE
    /// admitting the peer into [`IrohPeerMesh`]. Denies fail-closed even before original lease
    /// expiry.
    ///
    /// # Errors
    /// Returns [`RevocationLaneError::HostLane`] with
    /// [`PriorityRevocationLaneError::CapabilityRevoked`] if the capability was revoked.
    // r[impl molten.authority.midstream_observe_revocation]
    pub fn admit_capability_and_peer(
        &self,
        capability_id: &str,
        mesh: &crate::mesh_shell::IrohPeerMesh,
        peer: crate::mesh_shell::PeerAdmission,
    ) -> Result<(), RevocationLaneError> {
        self.host_lane.check_capability_not_revoked(capability_id).map_err(RevocationLaneError::HostLane)?;
        mesh.admit_peer(peer).map_err(RevocationLaneError::Transport)
    }
}

/// Target peer, authenticated sender, and optional dataspace replica for enforcing a priority
/// revocation.
pub struct EnforcementTarget<'a> {
    pub target_endpoint: iroh::EndpointId,
    pub authenticated_sender: &'a str,
    pub replica: Option<&'a mut molten_node_host::continuity_dataspace::ContinuityReplica>,
    pub now_tick: u64,
}

impl MeshPriorityRevocationEnforcer {
    /// Receive the next priority revocation frame from `molten/observe/1`, decode its canonical
    /// packed Preserves payload, immediately fence and close active `IrohPeerMesh` connections for
    /// `target.target_endpoint`, retract bound Continuity dataspace assertions in `target.replica`,
    /// measure real propagation latency (`<100 ms`), and emit a canonical
    /// [`PriorityRevocationEnforcementReceipt`].
    ///
    /// # Errors
    /// Returns exact [`RevocationLaneError`] variants fail-closed on decode error, channel fault,
    /// transport/dataspace denial, or `<100 ms` SLO violation.
    // r[impl molten.authority.midstream_observe_revocation]
    // r[impl molten.authority.ephemeral_hardware_attested_leases]
    pub async fn recv_and_enforce_next(
        &mut self,
        mesh: &crate::mesh_shell::IrohPeerMesh,
        target: EnforcementTarget<'_>,
        clock: &dyn RevocationClockPort,
    ) -> Result<molten_transport_fabric::revocation::PriorityRevocationEnforcementReceipt, RevocationLaneError> {
        let EnforcementTarget {
            target_endpoint,
            authenticated_sender,
            replica,
            now_tick,
        } = target;
        let frame = match self.rx.recv().await {
            Ok(frame) => frame,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                return Err(RevocationLaneError::ChannelClosed);
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                return Err(RevocationLaneError::ChannelLagged { skipped });
            }
        };

        let (directive, decoded_event_ref) =
            molten_transport_fabric::revocation::decode_priority_revocation_directive(&frame.wire_bytes)
                .map_err(RevocationLaneError::Codec)?;

        // 1. Validate directive & authorize revocation against Continuity dataspace BEFORE fencing
        //    transport peers so unauthorized/spoofed revocations never DoS healthy connections.
        let pre_elapsed_ms = clock.now_ms().saturating_sub(frame.published_at_ms);
        let outcome = self
            .host_lane
            .apply_revocation(&directive, molten_node_host::observability::EnforcementInput {
                authenticated_sender,
                replica,
                now_tick,
                observed_propagation_ms: pre_elapsed_ms,
                should_enforce_slo: true,
            })
            .map_err(RevocationLaneError::HostLane)?;

        // 2. Immediately halt & fence all active `IrohPeerMesh` connections for the revoked peer.
        let snapshot_before = mesh.snapshot().await.map_err(RevocationLaneError::Transport)?;
        let was_present = mesh.revoke_peer(target_endpoint).await.map_err(RevocationLaneError::Transport)?;
        let halted_streams = if was_present {
            u64::from(snapshot_before.pooled_connections).max(1)
        } else {
            0
        };

        let final_elapsed_ms = clock.now_ms().saturating_sub(frame.published_at_ms);
        if final_elapsed_ms >= molten_node_host::observability::PRIORITY_REVOCATION_SLO_MS {
            return Err(RevocationLaneError::SloExceeded {
                observed_ms: final_elapsed_ms,
                limit_ms: molten_node_host::observability::PRIORITY_REVOCATION_SLO_MS,
            });
        }

        let retracted_refs =
            outcome.dataspace_retraction.map(|r| r.receipt.retracted_assertion_refs).unwrap_or_default();
        debug_assert!(final_elapsed_ms < molten_node_host::observability::PRIORITY_REVOCATION_SLO_MS);
        debug_assert!(!decoded_event_ref.is_empty());

        Ok(molten_transport_fabric::revocation::build_priority_revocation_receipt(
            &decoded_event_ref,
            &directive,
            retracted_refs,
            molten_transport_fabric::revocation::EnforcementMetrics {
                halted_stream_count: halted_streams,
                observed_propagation_ms: final_elapsed_ms,
            },
        ))
    }
}

use molten_core::dag_sync::*;
use molten_fabric_transport::*;

use super::super::*;
use super::*;

const DAG_TRANSPORT_PROFILE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DAG_TRANSPORT_FRAMING_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const DAG_TRANSPORT_AUTHORITY_REF: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const DAG_TRANSPORT_OPERATION_REF: &str =
    "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const DAG_TRANSPORT_SESSION_REF: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const DAG_TRANSPORT_STREAM_REF: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const DAG_TRANSPORT_PEER_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const DAG_TRANSPORT_MEMBERSHIP_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const DAG_TRANSPORT_PRINCIPAL_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const DAG_TRANSPORT_TRUST_REF: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const DAG_TRANSPORT_CAPABILITY_REF: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const DAG_TRANSPORT_ALPN: &str = "molten/dag-sync/1";
pub(super) const DAG_TRANSPORT_SERVICE: &str = "dag-sync";
const DAG_TRANSPORT_PROTOCOL: &str = "dag-sync-v1";
const DAG_TRANSPORT_EXTENSION: &str = "dag-sync-system-extension";
pub(super) const DAG_TRANSPORT_GENERATION: u64 = 1;
const DAG_TRANSPORT_PROFILE_LIMIT: u64 = 16;
const DAG_TRANSPORT_FRAME_LIMIT: u64 = 4_096;
const DAG_TRANSPORT_DATAGRAM_LIMIT: u64 = 1_024;
const DAG_TRANSPORT_QUEUE_BYTE_LIMIT: u64 = 16_384;
const DAG_TRANSPORT_INFLIGHT_LIMIT: u64 = 8_192;
const DAG_TRANSPORT_DEADLINE_WINDOW: u64 = 64;
pub(super) const DAG_TRANSPORT_INITIAL_TICK: u64 = 1;
const DAG_TRANSPORT_LENGTH_PREFIX_BYTES: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransportFixtureKind {
    DeterministicSimulation,
    IrohLiveLoopback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportFixtureFault {
    CancelAt { sequence: usize },
    PartitionAt { sequence: usize },
}

#[octet::sealed_enum]
enum TransportMechanism {
    Deterministic(DeterministicAdapter),
    IrohLive {
        adapter: IrohAdapter,
        runtime: tokio::runtime::Runtime,
    },
}

pub struct FabricTransportBridge {
    mechanism: TransportMechanism,
    fault: Option<TransportFixtureFault>,
    session_id: ScopedTransportId,
    stream_id: ScopedTransportId,
    request_count: u64,
}

impl FabricTransportBridge {
    pub fn open(
        kind: TransportFixtureKind,
        fault: Option<TransportFixtureFault>,
    ) -> molten_node_host::error::Result<Self> {
        let mechanism = match kind {
            TransportFixtureKind::DeterministicSimulation => {
                let profile = transport_profile(TransportAdapterKind::DeterministicSimulation)?;
                TransportMechanism::Deterministic(DeterministicAdapter::new(profile)?)
            }
            TransportFixtureKind::IrohLiveLoopback => {
                if fault.is_some() {
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "live DAG loopback does not synthesize transport faults",
                    ));
                }
                let profile = transport_profile(TransportAdapterKind::IrohLive)?;
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| {
                    molten_node_host::error::Failure::invalid_harness(format!("DAG Iroh runtime failed: {error}"))
                })?;
                TransportMechanism::IrohLive {
                    adapter: IrohAdapter::new(profile)?,
                    runtime,
                }
            }
        };
        let mut adapter = Self {
            mechanism,
            fault,
            session_id: scoped_id(DAG_TRANSPORT_SESSION_REF),
            stream_id: scoped_id(DAG_TRANSPORT_STREAM_REF),
            request_count: 0,
        };
        adapter.apply_setup()?;
        debug_assert_eq!(adapter.request_count, 0);
        debug_assert!(matches!(kind, TransportFixtureKind::DeterministicSimulation) || adapter.fault.is_none());
        Ok(adapter)
    }

    pub const fn request_count(&self) -> u64 {
        self.request_count
    }

    fn apply_setup(&mut self) -> molten_node_host::error::Result<()> {
        for command in setup_commands() {
            self.execute_command(&command)?;
        }
        Ok(())
    }

    fn execute_command(&mut self, command: &TransportCommand) -> molten_node_host::error::Result<Transition> {
        match &mut self.mechanism {
            TransportMechanism::Deterministic(adapter) => adapter.execute_command(command).map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("simulated DAG transport failed: {error}"))
            }),
            TransportMechanism::IrohLive { adapter, .. } => adapter.execute_command(command).map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("live DAG transport failed: {error}"))
            }),
        }
    }

    fn cancel(&mut self) -> molten_node_host::error::Result<TransferOutcome> {
        let command = TransportCommand::Cancel {
            operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
            target: CancelTarget::Stream {
                session_id: self.session_id.clone(),
                stream_id: self.stream_id.clone(),
            },
        };
        let transition = self.execute_command(&command)?;
        Ok(TransferOutcome::Cancelled(transition.transition_ref))
    }

    fn partition(&mut self, request: &GraphFetchRequest) -> molten_node_host::error::Result<TransferOutcome> {
        let command = self.send_command(request)?;
        let TransportMechanism::Deterministic(adapter) = &mut self.mechanism else {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "partition injection requires the deterministic transport adapter",
            ));
        };
        let transition = adapter.execute_with_fault(&command, Some(SimulatedFault::Partition))?;
        Ok(TransferOutcome::Deferred(transition.transition_ref))
    }

    fn transfer(&mut self, request: &GraphFetchRequest) -> molten_node_host::error::Result<TransferOutcome> {
        let payload = request_payload(request);
        let encoded_bytes = payload.len() as u64;
        let observation_ref = match &mut self.mechanism {
            TransportMechanism::Deterministic(adapter) => {
                let send = send_command(&self.session_id, &self.stream_id, request, &payload)?;
                let _submitted = adapter.execute_command(&send).map_err(|error| {
                    molten_node_host::error::Failure::invalid_harness(format!("simulated DAG send failed: {error}"))
                })?;
                let acknowledged = adapter
                    .execute_command(&TransportCommand::AcknowledgeFrame {
                        operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
                        session_id: self.session_id.clone(),
                        stream_id: self.stream_id.clone(),
                        payload_bytes: encoded_bytes,
                    })
                    .map_err(|error| {
                        molten_node_host::error::Failure::invalid_harness(format!("simulated DAG ack failed: {error}"))
                    })?;
                acknowledged.transition_ref
            }
            TransportMechanism::IrohLive { adapter, runtime } => {
                runtime
                    .block_on(adapter.live_loopback_frame(LoopbackFrameInput {
                        session_id: &self.session_id,
                        stream_id: &self.stream_id,
                        operation_id: DAG_TRANSPORT_OPERATION_REF,
                        alpn: DAG_TRANSPORT_ALPN,
                        payload: &payload,
                        observed_tick: observed_tick(request.sequence)?,
                    }))?
                    .acknowledged
                    .transition_ref
            }
        };
        debug_assert!(encoded_bytes > 0);
        debug_assert!(!observation_ref.is_empty());
        Ok(TransferOutcome::Received(TransportEnvelope {
            object_ref: request.object_ref.clone(),
            assigned_peer: request.assigned_peer.clone(),
            encoded_bytes,
            transport_observation_ref: observation_ref,
        }))
    }

    fn send_command(&self, request: &GraphFetchRequest) -> molten_node_host::error::Result<TransportCommand> {
        send_command(&self.session_id, &self.stream_id, request, &request_payload(request))
    }
}

impl DagTransportPort for FabricTransportBridge {
    fn request(&mut self, request: &GraphFetchRequest) -> molten_node_host::error::Result<TransferOutcome> {
        let overflow = || molten_node_host::error::Failure::invalid_harness("DAG transport request count overflow");
        self.request_count = self.request_count.checked_add(1).ok_or_else(overflow)?;
        match self.fault {
            Some(TransportFixtureFault::CancelAt { sequence }) if sequence == request.sequence => self.cancel(),
            Some(TransportFixtureFault::PartitionAt { sequence }) if sequence == request.sequence => {
                self.partition(request)
            }
            None | Some(TransportFixtureFault::CancelAt { .. } | TransportFixtureFault::PartitionAt { .. }) => {
                self.transfer(request)
            }
        }
    }
}

fn transport_profile(kind: TransportAdapterKind) -> molten_node_host::error::Result<Profile> {
    profile(&TransportProfile {
        schema: TRANSPORT_PROFILE_SCHEMA.to_string(),
        profile_id: format!("dag-sync-{}", kind.as_str()),
        profile_ref: DAG_TRANSPORT_PROFILE_REF.to_string(),
        adapter_kind: kind,
        capabilities: vec![
            TransportCapability::BidirectionalStreams,
            TransportCapability::UnidirectionalStreams,
            TransportCapability::Datagrams,
        ],
        limits: TransportLimits {
            max_listeners: DAG_TRANSPORT_PROFILE_LIMIT,
            max_sessions: DAG_TRANSPORT_PROFILE_LIMIT,
            max_streams_per_session: DAG_TRANSPORT_PROFILE_LIMIT,
            max_frame_bytes: DAG_TRANSPORT_FRAME_LIMIT,
            max_datagram_bytes: DAG_TRANSPORT_DATAGRAM_LIMIT,
            max_queued_events: DAG_TRANSPORT_PROFILE_LIMIT,
            max_queued_bytes: DAG_TRANSPORT_QUEUE_BYTE_LIMIT,
            max_inflight_bytes: DAG_TRANSPORT_INFLIGHT_LIMIT,
            operation_deadline_ticks: DAG_TRANSPORT_DEADLINE_WINDOW,
        },
        non_claims: REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    })
}

fn protocol_descriptor() -> ProtocolDescriptor {
    ProtocolDescriptor {
        schema: TRANSPORT_PROTOCOL_SCHEMA.to_string(),
        protocol_id: DAG_TRANSPORT_PROTOCOL.to_string(),
        version: "v1".to_string(),
        alpn: DAG_TRANSPORT_ALPN.to_string(),
        extension_id: DAG_TRANSPORT_EXTENSION.to_string(),
        service_id: DAG_TRANSPORT_SERVICE.to_string(),
        generation: DAG_TRANSPORT_GENERATION,
        max_listeners: 1,
        requested_capabilities: vec![TransportCapability::BidirectionalStreams],
        framing: FramingProfile {
            profile_id: "dag-sync-length-delimited-blake3-v1".to_string(),
            profile_ref: DAG_TRANSPORT_FRAMING_REF.to_string(),
            max_frame_bytes: DAG_TRANSPORT_FRAME_LIMIT,
            length_prefix_bytes: DAG_TRANSPORT_LENGTH_PREFIX_BYTES,
            payload_hash_required: true,
        },
        cleanup_policy: ListenerCleanupPolicy::BoundedDrain {
            grace_ticks: DAG_TRANSPORT_DEADLINE_WINDOW,
        },
        registration_authority_ref: DAG_TRANSPORT_AUTHORITY_REF.to_string(),
        profile_ref: DAG_TRANSPORT_PROFILE_REF.to_string(),
    }
}

fn setup_commands() -> Vec<TransportCommand> {
    vec![
        TransportCommand::Register {
            operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
            descriptor: protocol_descriptor(),
        },
        TransportCommand::OpenSession {
            operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
            session_id: scoped_id(DAG_TRANSPORT_SESSION_REF),
            alpn: DAG_TRANSPORT_ALPN.to_string(),
            direction: SessionDirection::Outbound,
            peer: peer_endpoint(),
            observed_tick: DAG_TRANSPORT_INITIAL_TICK,
            deadline_tick: DAG_TRANSPORT_INITIAL_TICK.saturating_add(DAG_TRANSPORT_DEADLINE_WINDOW),
        },
        TransportCommand::OpenStream {
            operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
            session_id: scoped_id(DAG_TRANSPORT_SESSION_REF),
            stream_id: scoped_id(DAG_TRANSPORT_STREAM_REF),
            direction: StreamDirection::Bidirectional,
            initial_credit_bytes: DAG_TRANSPORT_INFLIGHT_LIMIT,
        },
    ]
}

fn peer_endpoint() -> PeerIdentityRefs {
    PeerIdentityRefs {
        transport_identity_ref: DAG_TRANSPORT_PEER_REF.to_string(),
        membership_ref: Some(DAG_TRANSPORT_MEMBERSHIP_REF.to_string()),
        application_principal_ref: Some(DAG_TRANSPORT_PRINCIPAL_REF.to_string()),
        trust_decision_ref: Some(DAG_TRANSPORT_TRUST_REF.to_string()),
        capability_authority_ref: Some(DAG_TRANSPORT_CAPABILITY_REF.to_string()),
        bootstrap_policy_ref: None,
    }
}

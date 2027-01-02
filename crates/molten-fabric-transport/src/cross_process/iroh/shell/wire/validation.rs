#[path = "validation/address.rs"]
mod address;

pub use self::address::frame_ref;
pub(in crate::cross_process::quic) use self::address::*;
use super::*;

pub(in crate::cross_process::quic) fn finalize_successful_session(
    input: SessionCloseInput<'_>,
) -> molten_node_host::error::Result<FrameEvidence> {
    let SessionCloseInput {
        mut session,
        role,
        descriptor_ref,
        session_ref,
        request_ref,
        remote_transport_identity_ref,
        frame,
    } = input;
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::Close)
        .map_err(|issues| validation_error("cross-process session close", &issues))?
        .next;
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::BeginCleanup)
        .map_err(|issues| validation_error("cross-process session cleanup", &issues))?
        .next;
    let cleanup_evidence_ref = cleanup_ref(
        CleanupIdentityRefs {
            identity_ref: session_ref,
            descriptor_ref,
        },
        session.identity.generation,
    );
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::CompleteCleanup {
        cleanup_evidence_ref: cleanup_evidence_ref.clone(),
    })
    .map_err(|issues| validation_error("cross-process session cleanup completion", &issues))?
    .next;
    debug_assert!(!cleanup_evidence_ref.is_empty());
    debug_assert!(!descriptor_ref.is_empty());
    Ok(FrameEvidence {
        role,
        descriptor_ref: descriptor_ref.to_string(),
        session_ref: session_ref.to_string(),
        request_ref: request_ref.to_string(),
        payload_ref: frame.payload_ref,
        acknowledgement_ref: frame.acknowledgement_ref,
        remote_transport_identity_ref: remote_transport_identity_ref.to_string(),
        payload_bytes: frame.payload_bytes,
        delivery: session.delivery,
        retry: session.retry,
        automatic_retry_count: session.automatic_retry_count,
        terminal_class: session.terminal_class.unwrap_or(SessionTerminalClass::Clean),
        cleanup_evidence_ref,
    })
}

pub(in crate::cross_process::quic) fn finalize_failed_session(
    mut session: CrossProcessSessionState,
    class: SessionTerminalClass,
) -> molten_node_host::error::Result<CrossProcessSessionState> {
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::Fail {
        class,
        delivery_definitive: false,
    })
    .map_err(|issues| validation_error("cross-process session failure", &issues))?
    .next;
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::BeginCleanup)
        .map_err(|issues| validation_error("cross-process failed-session cleanup", &issues))?
        .next;
    let cleanup_evidence_ref = cleanup_ref(
        CleanupIdentityRefs {
            identity_ref: &session.identity.session_ref,
            descriptor_ref: &session.identity.descriptor_ref,
        },
        session.identity.generation,
    );
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::CompleteCleanup {
        cleanup_evidence_ref,
    })
    .map_err(|issues| validation_error("cross-process failed-session cleanup completion", &issues))?
    .next;
    debug_assert_eq!(session.terminal_class, Some(class));
    debug_assert!(!session.identity.session_ref.is_empty());
    Ok(session)
}

pub(in crate::cross_process::quic) fn validate_listener_input(
    input: &ListenerInput,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::validate_content_ref(input.capability.capability_ref())?;
    molten_preserves_shell::validate_content_ref(&input.listener_identity_ref)?;
    molten_preserves_shell::validate_content_ref(&input.expected_peer_context_ref)?;
    molten_preserves_shell::validate_content_ref(&input.locator_cohort_ref)?;
    if !input.capability.permits_listener_bind(input.bind_addr) {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process Iroh listener requires an explicit loopback bind or its admitted unicast bind",
        ));
    }
    let has_core_caps = input.admission.registration_active
        && input.admission.transport_capability_active
        && input.admission.protocol_capability_active;
    let is_profile_ready = input.admission.profile_active && input.admission.listener_ready;
    if !has_core_caps || !is_profile_ready {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process listener capability admission is not fully active",
        ));
    }
    debug_assert!(has_core_caps);
    debug_assert!(is_profile_ready);
    validate_admitted_peers(&input.admitted_peers)
}

/// Admitted peers are a bounded table of distinct canonical `iroh:<EndpointId>` identities. An
/// empty table refuses every connection until `Listener::admit_peer` adds one.
pub(in crate::cross_process::quic) fn validate_admitted_peers(
    peers: &std::collections::BTreeMap<String, AdmittedPeer>,
) -> molten_node_host::error::Result<()> {
    if peers.len() > MAX_LISTENER_ADMITTED_PEERS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process listener admitted peer table exceeds its static bound",
        ));
    }
    let mut identities = std::collections::BTreeSet::new();
    for (peer_id, peer) in peers {
        if peer_id.is_empty() || peer_id.len() > MAX_ADMITTED_PEER_ID_BYTES {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process admitted peer id is empty or oversized",
            ));
        }
        molten_preserves_shell::validate_content_ref(&peer.peer_context_ref)?;
        let is_canonical = peer
            .public_endpoint_identity
            .strip_prefix("iroh:")
            .and_then(|id| id.parse::<iroh::EndpointId>().ok())
            .is_some_and(|id| format!("iroh:{id}") == peer.public_endpoint_identity);
        if !is_canonical {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process admitted peer identity is not a canonical Iroh endpoint identity",
            ));
        }
        if !identities.insert(peer.public_endpoint_identity.as_str()) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process admitted peers must have distinct endpoint identities",
            ));
        }
    }
    debug_assert_eq!(identities.len(), peers.len());
    debug_assert!(peers.len() <= MAX_LISTENER_ADMITTED_PEERS);
    Ok(())
}

pub(in crate::cross_process::quic) const MAX_ADMITTED_PEER_ID_BYTES: usize = 256;

pub(in crate::cross_process::quic) fn rejected(
    kind: ConnectionRejectionKind,
    failure: molten_node_host::error::Failure,
) -> ListenerPoll {
    ListenerPoll::Rejected(ConnectionRejection { kind, failure })
}

impl AdmittedPeer {
    /// Admit the peer behind a remote endpoint descriptor, for peers that dial with their listener
    /// key, under this listener's own `local_peer_context_ref`. The remote descriptor's expected
    /// context names what *that* listener requires of its peers, so it is never copied here.
    pub fn for_endpoint(endpoint: &Endpoint, local_peer_context_ref: &str) -> Self {
        Self {
            public_endpoint_identity: endpoint.descriptor.public_endpoint_identity.clone(),
            peer_context_ref: local_peer_context_ref.to_string(),
        }
    }
}

impl EndpointCapability {
    /// The public endpoint identity (`iroh:<EndpointId>`) this capability authenticates as.
    pub fn public_endpoint_identity(&self) -> String {
        format!("iroh:{}", self.secret_key.public())
    }
}

pub(in crate::cross_process::quic) fn validate_client_input(
    input: &ClientInput,
    payload: &[u8],
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::validate_content_ref(input.capability.capability_ref())?;
    validate_exchange_refs(FrameExchangeRefs {
        session_ref: &input.session_ref,
        request_ref: &input.request_ref,
    })?;
    if payload.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("cross-process payload must not be empty"));
    }
    if !input.capability.permits_client_bind(input.bind_addr) {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process Iroh client requires an explicit loopback bind or its admitted unicast bind",
        ));
    }
    Ok(())
}

pub(in crate::cross_process::quic) fn validate_exchange_refs(
    refs: FrameExchangeRefs<'_>,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::validate_content_ref(refs.session_ref)?;
    molten_preserves_shell::validate_content_ref(refs.request_ref)
}

//! Inbound session polling and exchange execution for [`super::Listener`].

use super::super::*;

struct AcceptedPeer {
    connection: iroh::endpoint::Connection,
    peer_id: String,
    observed_peer_context_ref: String,
    remote_transport_identity_ref: String,
}

impl Listener {
    pub(super) async fn poll_counted_frame<F>(
        &mut self,
        session_ref: &str,
        timeout: std::time::Duration,
        derive_request_ref: F,
    ) -> molten_node_host::error::Result<ListenerPoll>
    where
        F: FnOnce(&str, &[u8]) -> molten_node_host::error::Result<String>,
    {
        molten_preserves_shell::validate_content_ref(session_ref)?;
        if !self.state.is_ready() {
            return Err(molten_node_host::error::Failure::invalid_harness("cross-process listener is not ready"));
        }
        let accepted = match self.accept_admitted_peer(timeout).await? {
            Ok(accepted) => accepted,
            Err(poll) => return Ok(poll),
        };
        let mut session = match self.establish_inbound_session(session_ref, &accepted)? {
            Ok(session) => session,
            Err(poll) => return Ok(poll),
        };
        let derive = |payload: &[u8]| derive_request_ref(&accepted.peer_id, payload);
        let exchange =
            run_server_exchange(&accepted.connection, &mut session, derive, self.protocol.generation, timeout).await;
        let received = match exchange {
            Ok(exchange) => {
                let evidence = finalize_successful_session(SessionCloseInput {
                    session,
                    role: EndpointParticipantRole::Listener,
                    descriptor_ref: &self.endpoint_artifact.descriptor_ref,
                    session_ref,
                    request_ref: &exchange.request_ref,
                    remote_transport_identity_ref: &accepted.remote_transport_identity_ref,
                    frame: exchange.frame,
                })?;
                ReceivedFrame {
                    payload: exchange.payload,
                    evidence,
                    peer_id: accepted.peer_id,
                }
            }
            Err(failure) => {
                let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
                self.finish_listener_session()?;
                return Ok(rejected(ConnectionRejectionKind::Session, failure));
            }
        };
        self.finish_listener_session()?;
        debug_assert!(!received.peer_id.is_empty());
        debug_assert_eq!(received.evidence.role, EndpointParticipantRole::Listener);
        Ok(ListenerPoll::Received(received))
    }

    async fn accept_admitted_peer(
        &self,
        timeout: std::time::Duration,
    ) -> molten_node_host::error::Result<std::result::Result<AcceptedPeer, ListenerPoll>> {
        let incoming = match tokio::time::timeout(timeout, self.endpoint.accept()).await {
            Err(_) => return Ok(Err(ListenerPoll::Idle)),
            Ok(incoming) => incoming.ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("cross-process listener closed before accept")
            })?,
        };
        let connection = match tokio::time::timeout(timeout, incoming).await {
            Err(_) => {
                return Ok(Err(rejected(
                    ConnectionRejectionKind::Handshake,
                    molten_node_host::error::Failure::invalid_harness("cross-process listener handshake timed out"),
                )));
            }
            Ok(Err(failure)) => return Ok(Err(rejected(ConnectionRejectionKind::Handshake, error(failure)))),
            Ok(Ok(connection)) => connection,
        };
        let remote_endpoint_identity = format!("iroh:{}", connection.remote_id());
        let Some((peer_id, observed_peer_context_ref)) = self
            .admitted_peers
            .iter()
            .find(|(_, peer)| peer.public_endpoint_identity == remote_endpoint_identity)
            .map(|(peer_id, peer)| (peer_id.clone(), peer.peer_context_ref.clone()))
        else {
            connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
            return Ok(Err(rejected(
                ConnectionRejectionKind::UnadmittedPeer,
                molten_node_host::error::Failure::invalid_harness(
                    "cross-process listener refused an unadmitted remote endpoint",
                ),
            )));
        };
        let remote_transport_identity_ref = blake3_ref(connection.remote_id().to_string().as_bytes());
        debug_assert!(!peer_id.is_empty());
        debug_assert!(!remote_transport_identity_ref.is_empty());
        Ok(Ok(AcceptedPeer {
            connection,
            peer_id,
            observed_peer_context_ref,
            remote_transport_identity_ref,
        }))
    }

    fn establish_inbound_session(
        &mut self,
        session_ref: &str,
        accepted: &AcceptedPeer,
    ) -> molten_node_host::error::Result<std::result::Result<CrossProcessSessionState, ListenerPoll>> {
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::AcceptSession {
            callback_generation: self.protocol.generation,
        })
        .map_err(|issues| validation_error("cross-process listener accept", &issues))?
        .next;
        self.mark_session_in_flight();

        let dial_plan = dial_plan_from_descriptor(&self.endpoint_artifact.descriptor);
        let mut session = plan_cross_process_session(&dial_plan, session_ref, EndpointParticipantRole::Listener)
            .map_err(|issues| validation_error("cross-process inbound session plan", &issues))?;
        session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::BeginAccept {
            observed_descriptor_ref: self.endpoint_artifact.descriptor_ref.clone(),
            callback_generation: self.protocol.generation,
        })
        .map_err(|issues| validation_error("cross-process inbound accept", &issues))?
        .next;
        let established = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::Established {
            observed_peer_context_ref: accepted.observed_peer_context_ref.clone(),
            callback_generation: self.protocol.generation,
        });
        match established {
            Ok(transition) => {
                debug_assert!(self.in_flight_session);
                debug_assert!(!session_ref.is_empty());
                Ok(Ok(transition.next))
            }
            Err(issues) => {
                accepted.connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
                let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
                self.finish_listener_session()?;
                Ok(Err(rejected(
                    ConnectionRejectionKind::UnadmittedPeer,
                    validation_error("cross-process inbound establishment", &issues),
                )))
            }
        }
    }
}

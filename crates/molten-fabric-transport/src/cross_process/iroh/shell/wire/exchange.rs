use super::*;

/// A client endpoint whose local socket [`ClientEndpoint::bind`] has bound, ready to dial peers.
#[derive(Debug, Clone)]
pub struct BoundClient {
    pub(in crate::cross_process::quic) client: ClientEndpoint,
    pub(in crate::cross_process::quic) endpoint: iroh::Endpoint,
}

impl BoundClient {
    /// The network second step of [`ClientEndpoint::exchange_frame`]: admit `input` for
    /// `payload`, then dial and authenticate its endpoint within `timeout`. The returned
    /// connection carries `payload` with [`DialedExchange::exchange`], so a caller can bound the
    /// dial apart from the frame; dropping either future abandons the connection.
    // r[impl molten.fabric_transport.cross_process_session]
    pub async fn dial(
        &self,
        input: ClientInput,
        payload: &[u8],
        timeout: std::time::Duration,
    ) -> molten_node_host::error::Result<DialedExchange> {
        validate_client_input(&input, payload)?;
        if !self.client.is_bound_input(&input) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process client input is not bound to this client endpoint's address and capability",
            ));
        }
        let (dial_plan, mut session) = plan_client_session(&input, payload)?;
        let dialed = dial_client_connection(ClientDialInput {
            endpoint: &self.endpoint,
            endpoint_addr: endpoint_addr(&dial_plan)?,
            alpn: input.protocol.alpn.as_bytes(),
            session: &mut session,
            generation: input.protocol.generation,
            timeout,
        })
        .await;
        match dialed {
            Ok(connection) => {
                debug_assert!(self.client.is_bound_input(&input));
                debug_assert!(!payload.is_empty());
                Ok(DialedExchange {
                    bound: self.clone(),
                    payload_bytes: payload.len(),
                    input,
                    session,
                    connection,
                })
            }
            Err(failure) => {
                self.client.forget_closed_endpoint(&self.endpoint).await;
                let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
                Err(failure)
            }
        }
    }
}

/// One exchange whose connection [`BoundClient::dial`] established and authenticated, waiting to
/// carry its frame. Dropping it abandons the connection.
pub struct DialedExchange {
    bound: BoundClient,
    payload_bytes: usize,
    input: ClientInput,
    session: CrossProcessSessionState,
    connection: ClientConnection,
}

impl std::fmt::Debug for DialedExchange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DialedExchange")
            .field("bound", &self.bound)
            .field("request_ref", &self.input.request_ref)
            .field("payload_bytes", &self.payload_bytes)
            .finish()
    }
}

impl DialedExchange {
    /// The last step of [`ClientEndpoint::exchange_frame`]: carry `payload`, the payload the dial
    /// admitted, and await its acknowledgement, each step within `timeout`.
    // r[impl molten.fabric_transport.cross_process_session]
    pub async fn exchange(
        self,
        payload: &[u8],
        timeout: std::time::Duration,
    ) -> molten_node_host::error::Result<FrameEvidence> {
        let Self {
            bound,
            payload_bytes,
            input,
            mut session,
            connection,
        } = self;
        if payload.len() != payload_bytes {
            let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process exchange payload differs from the payload its dial admitted",
            ));
        }
        debug_assert_eq!(payload.len(), payload_bytes);
        debug_assert!(!input.request_ref.is_empty());
        let network = run_client_frame(ClientFrameInput {
            connection,
            session: &mut session,
            request_ref: &input.request_ref,
            payload,
            generation: input.protocol.generation,
            timeout,
        })
        .await;
        bound.client.forget_closed_endpoint(&bound.endpoint).await;
        finish_client_exchange(&input, session, network)
    }
}

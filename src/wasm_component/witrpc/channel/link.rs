//! Remote `b"MWR1"` framed `molten/fabric-wit-rpc/1` channel and bidirectional stream server.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;

const REMOTE_DUPLEX_BUFFER_BYTES: usize = 65_536;

/// Metadata describing one pooled QUIC remote connection entry (`(EndpointId, Alpn, Generation)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteConnectionMeta {
    pub pool_key: super::super::framing::PooledAlpnKey,
    pub stream_discriminator: [u8; 4],
    pub caller_endpoint_id: String,
    pub session_ref: String,
    pub is_zero_rtt: bool,
}

impl RemoteConnectionMeta {
    pub fn to_provenance(
        &self,
        observed_discriminator: [u8; 4],
    ) -> molten_wasm_policy_core::witrpc::model::TransportProvenance {
        molten_wasm_policy_core::witrpc::model::TransportProvenance::RemoteQuic {
            alpn: self.pool_key.alpn.clone(),
            stream_discriminator: observed_discriminator,
            caller_endpoint_id: self.caller_endpoint_id.clone(),
            callee_endpoint_id: self.pool_key.endpoint_id.clone(),
            session_ref: self.session_ref.clone(),
            generation: self.pool_key.generation,
            is_zero_rtt: self.is_zero_rtt,
        }
    }
}

/// Remote framed channel bound to a dedicated `molten/fabric-wit-rpc/1` ALPN pool entry and
/// `b"MWR1"` byte-level stream framing.
#[derive(Clone)]
pub struct Remote {
    meta: RemoteConnectionMeta,
    router: std::sync::Arc<super::super::dispatcher::Router>,
}

impl Remote {
    pub fn new(meta: RemoteConnectionMeta, router: std::sync::Arc<super::super::dispatcher::Router>) -> Self {
        Self { meta, router }
    }

    pub const fn meta(&self) -> &RemoteConnectionMeta {
        &self.meta
    }
}

pub(super) async fn invoke_remote(
    remote: &Remote,
    frame: super::super::framing::WireRequestFrame,
) -> Result<super::super::dispatcher::RpcCallOutcome, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let encoded_req = super::super::framing::encode_request_frame(&frame, remote.meta.stream_discriminator)?;
    let (mut client_stream, mut server_stream) = tokio::io::duplex(REMOTE_DUPLEX_BUFFER_BYTES);
    let router = std::sync::Arc::clone(&remote.router);
    let meta = remote.meta.clone();
    let server_task =
        tokio::spawn(async move { serve_framed_stream(&mut server_stream, &meta, router.as_ref()).await });
    super::super::framing::write_framed_bytes(&mut client_stream, &encoded_req).await?;
    let encoded_resp = super::super::framing::read_framed_bytes(&mut client_stream).await?;
    debug_assert!(!encoded_req.is_empty());
    debug_assert!(!encoded_resp.is_empty());
    match server_task.await {
        Ok(Ok(())) | Ok(Err(_)) | Err(_) => {}
    }
    match super::super::framing::decode_response_frame(&encoded_resp)? {
        super::super::framing::WireResponseFrame::Admitted {
            response_identity,
            wit_wire_bytes,
            preserves_bytes,
            transcript,
            transcript_ref,
        } => Ok(super::super::dispatcher::RpcCallOutcome {
            response_identity,
            wit_wire_bytes,
            preserves_bytes,
            transcript: super::super::dispatcher::RecordedRpcTranscript {
                record: *transcript,
                transcript_ref,
            },
        }),
        super::super::framing::WireResponseFrame::Denied {
            schema_id,
            class,
            detail,
            receipt_ref,
        } => Err(molten_wasm_policy_core::witrpc::model::DenialReceipt {
            schema_id,
            class,
            detail,
            receipt_ref,
        }),
    }
}

/// Serves one `b"MWR1"` framed bidirectional stream (such as a pooled QUIC bi-stream registered
/// under ALPN `molten/fabric-wit-rpc/1` on `iroh::protocol::Router`) against `Router`.
pub async fn serve_framed_stream<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    meta: &RemoteConnectionMeta,
    router: &super::super::dispatcher::Router,
) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let raw_req = super::super::framing::read_framed_bytes(stream).await?;
    let response_frame = match super::super::framing::decode_request_frame(&raw_req) {
        Ok((req_frame, observed_discriminator)) => {
            let provenance = meta.to_provenance(observed_discriminator);
            match router.dispatch(provenance, &req_frame).await {
                Ok(outcome) => super::super::framing::WireResponseFrame::Admitted {
                    response_identity: outcome.response_identity,
                    wit_wire_bytes: outcome.wit_wire_bytes,
                    preserves_bytes: outcome.preserves_bytes,
                    transcript: Box::new(outcome.transcript.record),
                    transcript_ref: outcome.transcript.transcript_ref,
                },
                Err(receipt) => super::super::framing::WireResponseFrame::Denied {
                    schema_id: receipt.schema_id,
                    class: receipt.class,
                    detail: receipt.detail,
                    receipt_ref: receipt.receipt_ref,
                },
            }
        }
        Err(receipt) => super::super::framing::WireResponseFrame::Denied {
            schema_id: receipt.schema_id,
            class: receipt.class,
            detail: receipt.detail,
            receipt_ref: receipt.receipt_ref,
        },
    };
    let encoded_resp = super::super::framing::encode_response_frame(&response_frame)?;
    debug_assert!(!raw_req.is_empty());
    debug_assert!(!encoded_resp.is_empty());
    super::super::framing::write_framed_bytes(stream, &encoded_resp).await
}

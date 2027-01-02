//! Clean-room `irpc`-inspired unified `Local` vs `Remote` typed RPC channel surface for
//! `molten-fabric-wit-rpc-v1` (zero `postcard`, zero 0-RTT, truthful transport provenance).
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

mod link;

pub use link::Remote;
pub use link::RemoteConnectionMeta;
pub use link::serve_framed_stream;

const LOCAL_CHANNEL_CAPACITY: usize = 64;

struct LocalEnvelope {
    frame: super::framing::WireRequestFrame,
    reply_tx: tokio::sync::oneshot::Sender<
        Result<super::dispatcher::RpcCallOutcome, molten_wasm_policy_core::witrpc::model::DenialReceipt>,
    >,
}

/// In-process typed channel carrying truthful `LocalInProcess` transport provenance.
#[derive(Clone)]
pub struct Local {
    sender: tokio::sync::mpsc::Sender<LocalEnvelope>,
    caller_instance_id: String,
    callee_instance_id: String,
    channel_ref: String,
    generation: u64,
}

impl Local {
    pub fn provenance(&self) -> molten_wasm_policy_core::witrpc::model::TransportProvenance {
        molten_wasm_policy_core::witrpc::model::TransportProvenance::LocalInProcess {
            caller_instance_id: self.caller_instance_id.clone(),
            callee_instance_id: self.callee_instance_id.clone(),
            channel_ref: self.channel_ref.clone(),
            generation: self.generation,
        }
    }
}

/// In-process server loop running the exact same `Router` admission and transcript checks as
/// remote QUIC streams.
pub struct LocalRpcServer {
    receiver: tokio::sync::mpsc::Receiver<LocalEnvelope>,
    router: std::sync::Arc<super::dispatcher::Router>,
    provenance: molten_wasm_policy_core::witrpc::model::TransportProvenance,
}

impl LocalRpcServer {
    pub fn pair(
        router: std::sync::Arc<super::dispatcher::Router>,
        caller_instance_id: impl Into<String>,
        callee_instance_id: impl Into<String>,
        generation: u64,
    ) -> (Local, Self) {
        let caller_instance_id = caller_instance_id.into();
        let callee_instance_id = callee_instance_id.into();
        let seed = format!("local-channel:{caller_instance_id}:{callee_instance_id}:{generation}");
        let channel_ref = molten_preserves_core::identity::ContentRef::of_bytes(seed.as_bytes()).into_string();
        let (sender, receiver) = tokio::sync::mpsc::channel(LOCAL_CHANNEL_CAPACITY);
        let channel = Local {
            sender,
            caller_instance_id,
            callee_instance_id,
            channel_ref,
            generation,
        };
        let provenance = channel.provenance();
        debug_assert!(!channel.channel_ref.is_empty());
        debug_assert_eq!(channel.generation, generation);
        let server = Self {
            receiver,
            router,
            provenance,
        };
        (channel, server)
    }

    /// Serves incoming local unary RPC envelopes concurrently inside a tracked `JoinSet`.
    pub async fn run(mut self) {
        let mut inflight = tokio::task::JoinSet::new();
        while let Some(envelope) = self.receiver.recv().await {
            while let Some(completed) = inflight.try_join_next() {
                match completed {
                    Ok(()) | Err(_) => {}
                }
            }
            let router = std::sync::Arc::clone(&self.router);
            let provenance = self.provenance.clone();
            inflight.spawn(async move {
                let result = router.dispatch(provenance, &envelope.frame).await;
                match envelope.reply_tx.send(result) {
                    Ok(()) | Err(_) => {}
                }
            });
        }
        while let Some(completed) = inflight.join_next().await {
            match completed {
                Ok(()) | Err(_) => {}
            }
        }
        debug_assert!(inflight.is_empty());
        debug_assert!(self.receiver.is_closed());
    }
}

/// Unified `irpc`-inspired typed RPC transport channel (`Local` vs `Remote`).
#[derive(Clone)]
#[octet::sealed_enum]
pub enum Transport {
    Local(Local),
    Remote(Remote),
}

/// Unified typed RPC client executing identically over `Local` in-process or `Remote` framed
/// `molten/fabric-wit-rpc/1` channels.
#[derive(Clone)]
pub struct RpcClient {
    transport: Transport,
}

impl RpcClient {
    pub const fn new(transport: Transport) -> Self {
        Self { transport }
    }

    pub const fn transport(&self) -> &Transport {
        &self.transport
    }

    /// Invokes one unary typed WIT RPC method over either the local in-process channel or the
    /// remote `b"MWR1"` framed `molten/fabric-wit-rpc/1` stream.
    pub async fn call(
        &self,
        input: super::dispatcher::RpcCallInput,
    ) -> Result<super::dispatcher::RpcCallOutcome, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        let request_identity = super::framing::measure_dual_identity(
            &input.wit_wire_bytes,
            &input.preserves_bytes,
            input.resources.max_request_bytes,
        )?;
        debug_assert!(!request_identity.preserves_ref.is_empty());
        debug_assert!(!request_identity.wit_wire_digest_ref.is_empty());
        let frame = super::framing::WireRequestFrame {
            profile_id: input.profile_id,
            codec: input.codec,
            caller: input.caller,
            callee: input.callee,
            method_scope: input.method_scope,
            authority: input.authority,
            resources: input.resources,
            delivery: input.delivery,
            retry_dedup: input.retry_dedup,
            request_identity,
            replay_context_ref: input.replay_context_ref,
            wit_wire_bytes: input.wit_wire_bytes,
            preserves_bytes: input.preserves_bytes,
        };
        match &self.transport {
            Transport::Local(local) => invoke_local(local, frame).await,
            Transport::Remote(remote_chan) => link::invoke_remote(remote_chan, frame).await,
        }
    }
}

async fn invoke_local(
    local: &Local,
    frame: super::framing::WireRequestFrame,
) -> Result<super::dispatcher::RpcCallOutcome, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    local.sender.send(LocalEnvelope { frame, reply_tx }).await.map_err(|_| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
            "local in-process RPC channel is closed",
        )
    })?;
    reply_rx.await.map_err(|_| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
            "local in-process RPC reply channel dropped before completion",
        )
    })?
}

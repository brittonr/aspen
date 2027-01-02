//! Pre-effect admission, concurrent multiplexed unary dispatch, retry/dedup enforcement, and
//! replayable canonical transcript recording for `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

mod transcript;

const MAX_TRANSCRIPT_RECORDS: usize = 4_096;
const MAX_DEDUP_ENTRIES: usize = 4_096;

/// Object-safe boxed future returned by a callee handler.
pub type CalleeFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// Verified callee invocation input passed only AFTER all pre-effect admission checks succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalleeInvocation {
    pub plan: molten_wasm_policy_core::witrpc::model::ExecutionPlan,
    pub wit_wire_bytes: Vec<u8>,
    pub preserves_bytes: Vec<u8>,
}

/// Dual-identity callee response bytes returned before canonical transcript sealing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalleeOutput {
    pub wit_wire_bytes: Vec<u8>,
    pub preserves_bytes: Vec<u8>,
}

/// Trait implemented by callee component executors behind `Dispatcher`.
pub trait CalleeHandler: Send + Sync {
    fn invoke(
        &self,
        invocation: CalleeInvocation,
    ) -> CalleeFuture<'_, Result<CalleeOutput, molten_wasm_policy_core::witrpc::model::DenialReceipt>>;
}

/// Complete caller-side input to dispatch one unary `molten-fabric-wit-rpc-v1` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcCallInput {
    pub profile_id: String,
    pub codec: molten_wasm_policy_core::witrpc::model::WireCodecKind,
    pub caller: molten_wasm_policy_core::witrpc::model::BundleBinding,
    pub callee: molten_wasm_policy_core::witrpc::model::BundleBinding,
    pub method_scope: molten_wasm_policy_core::witrpc::model::MethodScope,
    pub authority: molten_wasm_policy_core::witrpc::model::AuthorityBinding,
    pub resources: molten_wasm_policy_core::witrpc::model::ResourceBinding,
    pub delivery: molten_wasm_policy_core::witrpc::model::DeliveryBinding,
    pub retry_dedup: molten_wasm_policy_core::witrpc::model::RetryDedupContext,
    pub replay_context_ref: String,
    pub wit_wire_bytes: Vec<u8>,
    pub preserves_bytes: Vec<u8>,
}

/// Recorded canonical transcript paired with its verified BLAKE3 `transcript_ref`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedRpcTranscript {
    pub record: molten_wasm_policy_core::witrpc::model::TranscriptRecord,
    pub transcript_ref: String,
}

/// Verified outcome returned from an admitted unary `molten-fabric-wit-rpc-v1` invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcCallOutcome {
    pub response_identity: molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
    pub wit_wire_bytes: Vec<u8>,
    pub preserves_bytes: Vec<u8>,
    pub transcript: RecordedRpcTranscript,
}

/// Configuration for constructing one `Dispatcher`.
pub struct Config {
    pub hosted_callee: molten_wasm_policy_core::witrpc::model::BundleBinding,
    pub admitted_methods: Vec<String>,
    pub max_concurrent_streams: u32,
    pub handler: std::sync::Arc<dyn CalleeHandler>,
}

struct DedupRecord {
    dedup_key_ref: String,
    invocation_id: String,
}

struct RouterState {
    dedup_registry: std::collections::BTreeMap<String, DedupRecord>,
    transcripts: Vec<RecordedRpcTranscript>,
}

/// Concurrent multiplexed unary router for `molten-fabric-wit-rpc-v1` enforcing identical
/// admission, callee binding, retry/dedup, and replayable transcript laws on local and remote
/// channels.
pub struct Router {
    hosted_callee: molten_wasm_policy_core::witrpc::model::BundleBinding,
    admitted_methods: Vec<String>,
    max_concurrent_streams: u32,
    concurrency_gate: std::sync::Arc<tokio::sync::Semaphore>,
    next_sequence: std::sync::atomic::AtomicU64,
    state: std::sync::Mutex<RouterState>,
    handler: std::sync::Arc<dyn CalleeHandler>,
}

impl Router {
    pub fn new(config: Config) -> Result<Self, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        if config.max_concurrent_streams == 0 {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                "dispatcher max_concurrent_streams must be positive",
            ));
        }
        let permits = usize::try_from(config.max_concurrent_streams).map_err(|_| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                "max_concurrent_streams exceeds platform semaphore capacity",
            )
        })?;
        debug_assert!(permits > 0);
        debug_assert!(config.max_concurrent_streams > 0);
        Ok(Self {
            hosted_callee: config.hosted_callee,
            admitted_methods: config.admitted_methods,
            max_concurrent_streams: config.max_concurrent_streams,
            concurrency_gate: std::sync::Arc::new(tokio::sync::Semaphore::new(permits)),
            next_sequence: std::sync::atomic::AtomicU64::new(0),
            state: std::sync::Mutex::new(RouterState {
                dedup_registry: std::collections::BTreeMap::new(),
                transcripts: Vec::new(),
            }),
            handler: config.handler,
        })
    }

    pub fn transcripts(&self) -> Vec<RecordedRpcTranscript> {
        self.state.lock().map(|guard| guard.transcripts.clone()).unwrap_or_default()
    }

    /// Executes full pre-effect admission, callee component verification, dedup enforcement,
    /// bounded concurrent execution, and canonical transcript sealing for one framed call.
    pub async fn dispatch(
        &self,
        transport: molten_wasm_policy_core::witrpc::model::TransportProvenance,
        frame: &super::framing::WireRequestFrame,
    ) -> Result<RpcCallOutcome, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        let measured_request = super::framing::measure_dual_identity(
            &frame.wit_wire_bytes,
            &frame.preserves_bytes,
            frame.resources.max_request_bytes,
        )?;
        if measured_request != frame.request_identity {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptBindingMismatch,
                "request dual payload identity does not match measured WIT-wire and Preserves digests",
            ));
        }
        let plan_request = self.build_plan_request(transport, frame, measured_request);
        let plan = molten_wasm_policy_core::witrpc::planning::admit_call(&plan_request)?;
        self.verify_hosted_callee(&plan)?;
        self.verify_and_record_dedup(&plan.retry_dedup)?;
        if plan.delivery.max_concurrent_streams > self.max_concurrent_streams {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                "requested max_concurrent_streams exceeds dispatcher admission ceiling",
            ));
        }
        let _permit = self.concurrency_gate.acquire().await.map_err(|_| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                "dispatcher concurrency gate closed",
            )
        })?;
        let deadline = std::time::Duration::from_millis(plan.delivery.logical_deadline_ms);
        let invocation = CalleeInvocation {
            plan: plan.clone(),
            wit_wire_bytes: frame.wit_wire_bytes.clone(),
            preserves_bytes: frame.preserves_bytes.clone(),
        };
        let output = tokio::time::timeout(deadline, self.handler.invoke(invocation)).await.map_err(|_| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                "callee invocation exceeded logical deadline; projecting failure without retry",
            )
        })??;
        let response_identity = super::framing::measure_dual_identity(
            &output.wit_wire_bytes,
            &output.preserves_bytes,
            plan.resources.max_response_bytes,
        )?;
        let sequence = self.next_sequence.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let recorded = transcript::seal_and_verify(&plan, sequence, response_identity.clone())?;
        self.store_transcript(recorded.clone())?;
        debug_assert!(!recorded.transcript_ref.is_empty());
        debug_assert_eq!(recorded.record.sequence, sequence);
        Ok(RpcCallOutcome {
            response_identity,
            wit_wire_bytes: output.wit_wire_bytes,
            preserves_bytes: output.preserves_bytes,
            transcript: recorded,
        })
    }

    fn build_plan_request(
        &self,
        transport: molten_wasm_policy_core::witrpc::model::TransportProvenance,
        frame: &super::framing::WireRequestFrame,
        request_identity: molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
    ) -> molten_wasm_policy_core::witrpc::model::PlanRequest {
        molten_wasm_policy_core::witrpc::model::PlanRequest {
            profile_id: frame.profile_id.clone(),
            transport,
            codec: frame.codec,
            caller: frame.caller.clone(),
            callee: frame.callee.clone(),
            method_scope: frame.method_scope.clone(),
            admitted_methods: self.admitted_methods.clone(),
            authority: frame.authority.clone(),
            resources: frame.resources.clone(),
            delivery: frame.delivery.clone(),
            retry_dedup: frame.retry_dedup.clone(),
            request_identity,
            replay_context_ref: frame.replay_context_ref.clone(),
        }
    }

    fn verify_hosted_callee(
        &self,
        plan: &molten_wasm_policy_core::witrpc::model::ExecutionPlan,
    ) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        if plan.callee_component_ref != self.hosted_callee.component_ref {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptBindingMismatch,
                "substituted callee component_ref does not match hosted Mantle bundle",
            ));
        }
        Ok(())
    }

    fn verify_and_record_dedup(
        &self,
        retry_dedup: &molten_wasm_policy_core::witrpc::model::RetryDedupContext,
    ) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        let mut guard = self.state.lock().map_err(|_| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::RetryPolicyDenied,
                "dedup registry lock poisoned",
            )
        })?;
        if let Some(existing) = guard.dedup_registry.get(&retry_dedup.operation_id) {
            if existing.dedup_key_ref != retry_dedup.dedup_key_ref
                || existing.invocation_id != retry_dedup.invocation_id
            {
                return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::RetryPolicyDenied,
                    "operation replay under a different retry/dedup identity is denied",
                ));
            }
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::RetryPolicyDenied,
                "duplicate invocation replay is denied under zero automatic retries",
            ));
        }
        if guard.dedup_registry.len() >= MAX_DEDUP_ENTRIES {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
                "dedup registry capacity ceiling reached",
            ));
        }
        guard.dedup_registry.insert(retry_dedup.operation_id.clone(), DedupRecord {
            dedup_key_ref: retry_dedup.dedup_key_ref.clone(),
            invocation_id: retry_dedup.invocation_id.clone(),
        });
        debug_assert!(guard.dedup_registry.len() <= MAX_DEDUP_ENTRIES);
        debug_assert!(guard.dedup_registry.contains_key(&retry_dedup.operation_id));
        Ok(())
    }

    fn store_transcript(
        &self,
        recorded: RecordedRpcTranscript,
    ) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        let mut guard = self.state.lock().map_err(|_| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptTampered,
                "transcript log lock poisoned",
            )
        })?;
        if guard.transcripts.len() >= MAX_TRANSCRIPT_RECORDS {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
                "transcript log capacity ceiling reached",
            ));
        }
        guard.transcripts.push(recorded);
        Ok(())
    }
}

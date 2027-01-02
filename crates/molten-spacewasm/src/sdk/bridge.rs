//! SpaceWasm [`authority::EffectPort`] bridge, bounded [`GuestContext`], and [`FabricActor`]
//! guest actor trait.

use super::types::EffectBackend;

/// SpaceWasm [`authority::EffectPort`] bridge backed by a capability-gated
/// [`TypedEffectDispatcher`].
pub struct SpaceWasmEffectPort<B: EffectBackend> {
    dispatcher: std::cell::RefCell<super::router::TypedEffectDispatcher<B>>,
}

impl<B: EffectBackend> SpaceWasmEffectPort<B> {
    pub fn new(dispatcher: super::router::TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher: std::cell::RefCell::new(dispatcher),
        }
    }

    pub fn receipts(&self) -> Result<Vec<super::types::EffectAuditReceipt>, crate::continuation::Failure> {
        let guard = self
            .dispatcher
            .try_borrow()
            .map_err(|_| crate::continuation::Failure::Denied("reentrant-effect-receipt-read".into()))?;
        Ok(guard.receipts().to_vec())
    }
}

impl<B: EffectBackend> crate::authority::EffectPort for SpaceWasmEffectPort<B> {
    fn perform(&self, name: &str, bytes: &[u8]) -> Result<crate::host::Reply, crate::continuation::Failure> {
        if name != super::types::EFFECT_HOSTCALL_NAME {
            return Err(crate::continuation::Failure::Denied(format!("undeclared-spacewasm-hostcall:{name}")));
        }
        let mut dispatcher = self
            .dispatcher
            .try_borrow_mut()
            .map_err(|_| crate::continuation::Failure::Denied("reentrant-effect-dispatch".into()))?;
        let reply_bytes =
            dispatcher.dispatch_wire(bytes).map_err(super::types::EffectDispatchError::into_spacewasm_failure)?;
        Ok(crate::host::Reply {
            bytes: reply_bytes,
            pause: false,
        })
    }
}

/// Bounded turn context exposing ergonomic typed effects to SpaceWasm guest actors.
pub struct GuestContext<'a, B: EffectBackend> {
    dispatcher: &'a mut super::router::TypedEffectDispatcher<B>,
    memory_used: u64,
}

impl<'a, B: EffectBackend> GuestContext<'a, B> {
    pub fn new(dispatcher: &'a mut super::router::TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher,
            memory_used: 0,
        }
    }

    pub fn reserve_memory(&mut self, bytes: u64) -> Result<(), super::types::EffectDispatchError> {
        let max_mem = self.dispatcher.budget().max_memory_bytes;
        let Some(remaining) = max_mem.checked_sub(self.memory_used) else {
            return Err(super::types::EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining: 0,
            });
        };
        let Some(next) = self.memory_used.checked_add(bytes) else {
            return Err(super::types::EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        };
        if next > max_mem {
            return Err(super::types::EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        }
        self.memory_used = next;
        debug_assert!(self.memory_used <= max_mem);
        debug_assert!(bytes <= remaining);
        Ok(())
    }

    pub fn kv_read(&mut self, key: impl Into<String>) -> Result<Option<Vec<u8>>, super::types::EffectDispatchError> {
        match self.dispatcher.dispatch(super::envelope::EffectRequest::KvRead { key: key.into() })? {
            super::envelope::EffectResponse::KvValue(v) => Ok(v),
            super::envelope::EffectResponse::Ack
            | super::envelope::EffectResponse::DataspaceHandle(_)
            | super::envelope::EffectResponse::BlobBytes(_)
            | super::envelope::EffectResponse::BlobStored { .. } => {
                Err(super::types::EffectDispatchError::UnexpectedResponse { expected: "KvValue" })
            }
        }
    }

    pub fn kv_write(
        &mut self,
        key: impl Into<String>,
        value: Vec<u8>,
    ) -> Result<(), super::types::EffectDispatchError> {
        match self.dispatcher.dispatch(super::envelope::EffectRequest::KvWrite { key: key.into(), value })? {
            super::envelope::EffectResponse::Ack => Ok(()),
            super::envelope::EffectResponse::KvValue(_)
            | super::envelope::EffectResponse::DataspaceHandle(_)
            | super::envelope::EffectResponse::BlobBytes(_)
            | super::envelope::EffectResponse::BlobStored { .. } => {
                Err(super::types::EffectDispatchError::UnexpectedResponse { expected: "Ack" })
            }
        }
    }

    pub fn emit_telemetry(
        &mut self,
        metric: impl Into<String>,
        value: u64,
    ) -> Result<(), super::types::EffectDispatchError> {
        match self.dispatcher.dispatch(super::envelope::EffectRequest::EmitTelemetry {
            metric: metric.into(),
            value,
        })? {
            super::envelope::EffectResponse::Ack => Ok(()),
            super::envelope::EffectResponse::KvValue(_)
            | super::envelope::EffectResponse::DataspaceHandle(_)
            | super::envelope::EffectResponse::BlobBytes(_)
            | super::envelope::EffectResponse::BlobStored { .. } => {
                Err(super::types::EffectDispatchError::UnexpectedResponse { expected: "Ack" })
            }
        }
    }
}

/// Ergonomic fabric actor trait for SpaceWasm guests (<50 LOC per actor).
pub trait FabricActor {
    type State;
    type Input;
    type Output;
    type Error;

    fn required_capabilities(&self) -> &'static [super::types::EffectCapability];

    fn handle_turn<B: EffectBackend>(
        &mut self,
        state: &mut Self::State,
        input: Self::Input,
        ctx: &mut GuestContext<'_, B>,
    ) -> Result<Self::Output, Self::Error>;
}

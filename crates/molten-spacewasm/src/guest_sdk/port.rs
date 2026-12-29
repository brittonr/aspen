//! SpaceWasm [`authority::EffectPort`] bridge, bounded [`GuestContext`], and [`FabricActor`]
//! guest actor trait.

use std::cell::RefCell;

use super::dispatcher::TypedEffectDispatcher;
use super::envelope::EffectRequest;
use super::envelope::EffectResponse;
use super::types::EFFECT_HOSTCALL_NAME;
use super::types::EffectAuditReceipt;
use super::types::EffectBackend;
use super::types::EffectCapability;
use super::types::EffectDispatchError;
use crate::authority;
use crate::continuation;
use crate::host;

/// SpaceWasm [`authority::EffectPort`] bridge backed by a capability-gated
/// [`TypedEffectDispatcher`].
pub struct SpaceWasmEffectPort<B: EffectBackend> {
    dispatcher: RefCell<TypedEffectDispatcher<B>>,
}

impl<B: EffectBackend> SpaceWasmEffectPort<B> {
    pub fn new(dispatcher: TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher: RefCell::new(dispatcher),
        }
    }

    pub fn receipts(&self) -> Result<Vec<EffectAuditReceipt>, continuation::Failure> {
        let guard = self
            .dispatcher
            .try_borrow()
            .map_err(|_| continuation::Failure::Denied("reentrant-effect-receipt-read".into()))?;
        Ok(guard.receipts().to_vec())
    }
}

impl<B: EffectBackend> authority::EffectPort for SpaceWasmEffectPort<B> {
    fn perform(&self, name: &str, bytes: &[u8]) -> Result<host::Reply, continuation::Failure> {
        if name != EFFECT_HOSTCALL_NAME {
            return Err(continuation::Failure::Denied(format!("undeclared-spacewasm-hostcall:{name}")));
        }
        let mut dispatcher = self
            .dispatcher
            .try_borrow_mut()
            .map_err(|_| continuation::Failure::Denied("reentrant-effect-dispatch".into()))?;
        let reply_bytes = dispatcher.dispatch_wire(bytes).map_err(EffectDispatchError::into_spacewasm_failure)?;
        Ok(host::Reply {
            bytes: reply_bytes,
            pause: false,
        })
    }
}

/// Bounded turn context exposing ergonomic typed effects to SpaceWasm guest actors.
pub struct GuestContext<'a, B: EffectBackend> {
    dispatcher: &'a mut TypedEffectDispatcher<B>,
    memory_used: usize,
}

impl<'a, B: EffectBackend> GuestContext<'a, B> {
    pub fn new(dispatcher: &'a mut TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher,
            memory_used: 0,
        }
    }

    pub fn reserve_memory(&mut self, bytes: usize) -> Result<(), EffectDispatchError> {
        let max_mem = self.dispatcher.budget().max_memory_bytes;
        let Some(remaining) = max_mem.checked_sub(self.memory_used) else {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining: 0,
            });
        };
        let Some(next) = self.memory_used.checked_add(bytes) else {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        };
        if next > max_mem {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        }
        self.memory_used = next;
        Ok(())
    }

    pub fn kv_read(&mut self, key: impl Into<String>) -> Result<Option<Vec<u8>>, EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::KvRead { key: key.into() })? {
            EffectResponse::KvValue(v) => Ok(v),
            EffectResponse::Ack
            | EffectResponse::DataspaceHandle(_)
            | EffectResponse::BlobBytes(_)
            | EffectResponse::BlobStored { .. } => Err(EffectDispatchError::UnexpectedResponse { expected: "KvValue" }),
        }
    }

    pub fn kv_write(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::KvWrite { key: key.into(), value })? {
            EffectResponse::Ack => Ok(()),
            EffectResponse::KvValue(_)
            | EffectResponse::DataspaceHandle(_)
            | EffectResponse::BlobBytes(_)
            | EffectResponse::BlobStored { .. } => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }

    pub fn emit_telemetry(&mut self, metric: impl Into<String>, value: u64) -> Result<(), EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::EmitTelemetry {
            metric: metric.into(),
            value,
        })? {
            EffectResponse::Ack => Ok(()),
            EffectResponse::KvValue(_)
            | EffectResponse::DataspaceHandle(_)
            | EffectResponse::BlobBytes(_)
            | EffectResponse::BlobStored { .. } => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }
}

/// Ergonomic fabric actor trait for SpaceWasm guests (<50 LOC per actor).
pub trait FabricActor {
    type State;
    type Input;
    type Output;
    type Error;

    fn required_capabilities(&self) -> &'static [EffectCapability];

    fn handle_turn<B: EffectBackend>(
        &mut self,
        state: &mut Self::State,
        input: Self::Input,
        ctx: &mut GuestContext<'_, B>,
    ) -> Result<Self::Output, Self::Error>;
}

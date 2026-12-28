//! Ergonomic `#![no_std]` fabric actor contract, turn context, and bounded turn runner.

use alloc::string::ToString;

/// Ergonomic `#![no_std]` actor turn context wrapping [`super::BoundedGuestGuard`] and
/// [`super::GuestEffectHost`].
pub struct GuestContext<'a> {
    actor_id: &'a str,
    turn: u64,
    guard: super::BoundedGuestGuard,
    host: &'a mut dyn super::GuestEffectHost,
}

impl<'a> GuestContext<'a> {
    pub fn new(
        actor_id: &'a str,
        turn: u64,
        budget: super::EffectBudget,
        host: &'a mut dyn super::GuestEffectHost,
    ) -> Self {
        Self {
            actor_id,
            turn,
            guard: super::BoundedGuestGuard::from_budget(budget),
            host,
        }
    }

    pub fn actor_id(&self) -> &'a str {
        self.actor_id
    }

    pub const fn turn(&self) -> u64 {
        self.turn
    }

    pub const fn guard(&self) -> &super::BoundedGuestGuard {
        &self.guard
    }

    pub fn charge_compute(&mut self, fuel: u64) -> Result<(), super::EffectDispatchError> {
        self.guard.charge_fuel(fuel).map_err(super::EffectDispatchError::GuestGuard)
    }

    pub fn reserve_scratch(&mut self, bytes: usize) -> Result<(), super::EffectDispatchError> {
        self.guard.reserve_memory(bytes).map_err(super::EffectDispatchError::GuestGuard)
    }

    pub fn invoke(
        &mut self,
        request: super::EffectRequest,
    ) -> Result<super::EffectResponse, super::EffectDispatchError> {
        self.guard.record_effect().map_err(super::EffectDispatchError::GuestGuard)?;
        self.host.invoke_effect(request)
    }

    pub fn kv_read(
        &mut self,
        key: impl Into<alloc::string::String>,
    ) -> Result<Option<alloc::vec::Vec<u8>>, super::EffectDispatchError> {
        match self.invoke(super::EffectRequest::KvRead { key: key.into() })? {
            super::EffectResponse::KvValue(value) => Ok(value),
            super::EffectResponse::Ack
            | super::EffectResponse::DataspaceHandle(_)
            | super::EffectResponse::BlobBytes(_)
            | super::EffectResponse::BlobStored { .. }
            | super::EffectResponse::Denied { .. } => {
                Err(super::EffectDispatchError::UnexpectedResponse { expected: "KvValue" })
            }
        }
    }

    pub fn kv_write(
        &mut self,
        key: impl Into<alloc::string::String>,
        value: alloc::vec::Vec<u8>,
    ) -> Result<(), super::EffectDispatchError> {
        expect_ack(self.invoke(super::EffectRequest::KvWrite { key: key.into(), value })?)
    }

    pub fn dataspace_assert(
        &mut self,
        assertion: alloc::vec::Vec<u8>,
    ) -> Result<alloc::string::String, super::EffectDispatchError> {
        match self.invoke(super::EffectRequest::DataspaceAssert { assertion })? {
            super::EffectResponse::DataspaceHandle(handle) => Ok(handle),
            super::EffectResponse::KvValue(_)
            | super::EffectResponse::Ack
            | super::EffectResponse::BlobBytes(_)
            | super::EffectResponse::BlobStored { .. }
            | super::EffectResponse::Denied { .. } => Err(super::EffectDispatchError::UnexpectedResponse {
                expected: "DataspaceHandle",
            }),
        }
    }

    pub fn dataspace_retract(
        &mut self,
        handle: impl Into<alloc::string::String>,
    ) -> Result<(), super::EffectDispatchError> {
        expect_ack(self.invoke(super::EffectRequest::DataspaceRetract { handle: handle.into() })?)
    }

    pub fn timer_schedule(
        &mut self,
        timer_id: impl Into<alloc::string::String>,
        delay_ticks: u64,
    ) -> Result<(), super::EffectDispatchError> {
        expect_ack(self.invoke(super::EffectRequest::TimerSchedule {
            timer_id: timer_id.into(),
            delay_ticks,
        })?)
    }

    pub fn blob_get(
        &mut self,
        content_ref: impl Into<alloc::string::String>,
    ) -> Result<alloc::vec::Vec<u8>, super::EffectDispatchError> {
        match self.invoke(super::EffectRequest::BlobGet {
            content_ref: content_ref.into(),
        })? {
            super::EffectResponse::BlobBytes(bytes) => Ok(bytes),
            super::EffectResponse::KvValue(_)
            | super::EffectResponse::Ack
            | super::EffectResponse::DataspaceHandle(_)
            | super::EffectResponse::BlobStored { .. }
            | super::EffectResponse::Denied { .. } => {
                Err(super::EffectDispatchError::UnexpectedResponse { expected: "BlobBytes" })
            }
        }
    }

    pub fn blob_put(
        &mut self,
        payload: alloc::vec::Vec<u8>,
    ) -> Result<alloc::string::String, super::EffectDispatchError> {
        match self.invoke(super::EffectRequest::BlobPut { payload })? {
            super::EffectResponse::BlobStored { content_ref } => Ok(content_ref),
            super::EffectResponse::KvValue(_)
            | super::EffectResponse::Ack
            | super::EffectResponse::DataspaceHandle(_)
            | super::EffectResponse::BlobBytes(_)
            | super::EffectResponse::Denied { .. } => {
                Err(super::EffectDispatchError::UnexpectedResponse { expected: "BlobStored" })
            }
        }
    }

    pub fn emit_telemetry(
        &mut self,
        metric: impl Into<alloc::string::String>,
        value: u64,
    ) -> Result<(), super::EffectDispatchError> {
        expect_ack(self.invoke(super::EffectRequest::EmitTelemetry {
            metric: metric.into(),
            value,
        })?)
    }
}

fn expect_ack(response: super::EffectResponse) -> Result<(), super::EffectDispatchError> {
    match response {
        super::EffectResponse::Ack => Ok(()),
        super::EffectResponse::KvValue(_)
        | super::EffectResponse::DataspaceHandle(_)
        | super::EffectResponse::BlobBytes(_)
        | super::EffectResponse::BlobStored { .. }
        | super::EffectResponse::Denied { .. } => {
            Err(super::EffectDispatchError::UnexpectedResponse { expected: "Ack" })
        }
    }
}

/// Ergonomic `#![no_std]` fabric actor contract (<50 LOC per actor).
pub trait FabricActor {
    type State;
    type Input;
    type Output;
    type Error;

    fn actor_name(&self) -> &'static str;

    fn required_capabilities(&self) -> &'static [super::EffectCapability];

    fn handle_turn(
        &mut self,
        state: &mut Self::State,
        input: Self::Input,
        ctx: &mut GuestContext<'_>,
    ) -> Result<Self::Output, Self::Error>;
}

/// Summary returned by [`run_actor_turn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorTurnOutcome<O> {
    pub output: O,
    pub guest_fuel_spent: u64,
    pub host_fuel_spent: u64,
    pub guest_memory_used: usize,
    pub effects_dispatched: u32,
}

/// Executes one bounded turn of `actor` against a capability-gated
/// [`super::TypedEffectDispatcher`].
pub fn run_actor_turn<A, B>(
    actor: &mut A,
    state: &mut A::State,
    input: A::Input,
    dispatcher: &mut super::TypedEffectDispatcher<B>,
) -> Result<ActorTurnOutcome<A::Output>, A::Error>
where
    A: FabricActor,
    B: super::EffectBackend,
{
    let actor_id = dispatcher.actor_id().to_string();
    let turn = dispatcher.turn();
    let budget = dispatcher.budget();
    let mut ctx = GuestContext::new(&actor_id, turn, budget, dispatcher);
    let output = actor.handle_turn(state, input, &mut ctx)?;
    let guest_fuel_spent = ctx.guard().fuel_spent();
    let guest_memory_used = ctx.guard().memory_used();
    let host_fuel_spent = dispatcher.fuel_spent();
    let effects_dispatched = dispatcher.effects_dispatched();
    Ok(ActorTurnOutcome {
        output,
        guest_fuel_spent,
        host_fuel_spent,
        guest_memory_used,
        effects_dispatched,
    })
}

//! Capability-gated host effect dispatcher and backend port.

use alloc::string::ToString;

/// Host backend port executing already-authorized, within-budget typed effects.
pub trait EffectBackend {
    fn execute_effect(
        &mut self,
        actor_id: &str,
        request: &super::EffectRequest,
    ) -> Result<super::EffectResponse, alloc::string::String>;
}

/// Narrow host bridge consumed by [`super::GuestContext`].
pub trait GuestEffectHost {
    fn invoke_effect(
        &mut self,
        request: super::EffectRequest,
    ) -> Result<super::EffectResponse, super::EffectDispatchError>;
}

/// Capability-gated host dispatcher for `molten.wasm.component.effects.v1`.
pub struct TypedEffectDispatcher<B: EffectBackend> {
    actor_id: alloc::string::String,
    turn: u64,
    allowlist: super::ActorCapabilityAllowlist,
    budget: super::EffectBudget,
    fuel_spent: u64,
    effects_dispatched: u32,
    next_sequence: u32,
    receipts: alloc::vec::Vec<super::EffectAuditReceipt>,
    backend: B,
}

struct DispatchContext {
    effect_id: alloc::string::String,
    capability: Option<super::EffectCapability>,
    request_ref: alloc::string::String,
    payload_bytes: u64,
}

impl<B: EffectBackend> TypedEffectDispatcher<B> {
    /// Constructs a new dispatcher after validating `budget` fail-closed.
    pub fn new(
        actor_id: impl Into<alloc::string::String>,
        turn: u64,
        allowlist: super::ActorCapabilityAllowlist,
        budget: super::EffectBudget,
        backend: B,
    ) -> Result<Self, super::EffectDispatchError> {
        budget.validate()?;
        Ok(Self {
            actor_id: actor_id.into(),
            turn,
            allowlist,
            budget,
            fuel_spent: 0,
            effects_dispatched: 0,
            next_sequence: 0,
            receipts: alloc::vec::Vec::new(),
            backend,
        })
    }

    /// Dispatches one typed [`super::EffectRequest`] through capability, payload, count, and fuel
    /// gates.
    pub fn dispatch(
        &mut self,
        request: super::EffectRequest,
    ) -> Result<super::EffectResponse, super::EffectDispatchError> {
        let encoded_request = request.encode_canonical();
        let mut ctx = DispatchContext {
            effect_id: request.effect_id().to_string(),
            capability: request.required_capability(),
            request_ref: crate::refs::content_ref(&encoded_request),
            payload_bytes: super::usize_to_u64(encoded_request.len()),
        };
        let (next_effects, fuel_cost, next_fuel_spent) = match self.authorize_request(&ctx) {
            Ok(plan) => plan,
            Err((outcome, error)) => return self.deny(ctx, 0, outcome, error),
        };
        self.fuel_spent = next_fuel_spent;
        self.effects_dispatched = next_effects;
        match self.backend.execute_effect(&self.actor_id, &request) {
            Ok(response) => {
                let encoded_response = response.encode_canonical();
                let response_bytes = super::usize_to_u64(encoded_response.len());
                if response_bytes > self.budget.max_payload_bytes {
                    ctx.payload_bytes = response_bytes;
                    return self.deny(
                        ctx,
                        fuel_cost,
                        super::EffectAuditOutcome::DeniedPayloadLimit,
                        super::EffectDispatchError::PayloadLimitExceeded {
                            observed: response_bytes,
                            max_bytes: self.budget.max_payload_bytes,
                        },
                    );
                }
                let response_ref = crate::refs::content_ref(&encoded_response);
                debug_assert!(response_bytes <= self.budget.max_payload_bytes);
                debug_assert!(!response_ref.is_empty());
                self.record_receipt(ctx, Some(response_ref), fuel_cost, super::EffectAuditOutcome::Allowed);
                Ok(response)
            }
            Err(detail) => {
                let effect_id = ctx.effect_id.clone();
                self.deny(
                    ctx,
                    fuel_cost,
                    super::EffectAuditOutcome::DeniedBackendFailure,
                    super::EffectDispatchError::BackendFailure { effect_id, detail },
                )
            }
        }
    }

    fn authorize_request(
        &self,
        ctx: &DispatchContext,
    ) -> Result<(u32, u64, u64), (super::EffectAuditOutcome, super::EffectDispatchError)> {
        let Some(capability) = ctx.capability else {
            return Err((super::EffectAuditOutcome::DeniedUndeclared, super::EffectDispatchError::UndeclaredEffect {
                effect_id: ctx.effect_id.clone(),
            }));
        };
        if !self.allowlist.allows(capability) {
            return Err((super::EffectAuditOutcome::DeniedCapability, super::EffectDispatchError::CapabilityDenied {
                actor_id: self.actor_id.clone(),
                capability,
            }));
        }
        if ctx.payload_bytes > self.budget.max_payload_bytes {
            return Err((
                super::EffectAuditOutcome::DeniedPayloadLimit,
                super::EffectDispatchError::PayloadLimitExceeded {
                    observed: ctx.payload_bytes,
                    max_bytes: self.budget.max_payload_bytes,
                },
            ));
        }
        debug_assert!(self.allowlist.allows(capability));
        debug_assert!(ctx.payload_bytes <= self.budget.max_payload_bytes);
        self.check_turn_limits(ctx.payload_bytes)
    }

    fn check_turn_limits(
        &self,
        payload_bytes: u64,
    ) -> Result<(u32, u64, u64), (super::EffectAuditOutcome, super::EffectDispatchError)> {
        let Some(next_effects) = self.effects_dispatched.checked_add(1) else {
            return Err((
                super::EffectAuditOutcome::DeniedEffectCount,
                super::EffectDispatchError::EffectCountExceeded {
                    observed: u32::MAX,
                    max_effects: self.budget.max_effects_per_turn,
                },
            ));
        };
        if next_effects > self.budget.max_effects_per_turn {
            return Err((
                super::EffectAuditOutcome::DeniedEffectCount,
                super::EffectDispatchError::EffectCountExceeded {
                    observed: next_effects,
                    max_effects: self.budget.max_effects_per_turn,
                },
            ));
        }
        let payload_fuel = payload_bytes.div_ceil(64);
        let fuel_remaining = self.fuel_remaining();
        let Some(fuel_cost) = self.budget.fuel_per_effect.checked_add(payload_fuel) else {
            return Err((super::EffectAuditOutcome::DeniedFuelExhausted, super::EffectDispatchError::FuelExhausted {
                requested: u64::MAX,
                remaining: fuel_remaining,
            }));
        };
        let Some(next_fuel_spent) = self.fuel_spent.checked_add(fuel_cost) else {
            return Err((super::EffectAuditOutcome::DeniedFuelExhausted, super::EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            }));
        };
        if next_fuel_spent > self.budget.max_fuel {
            return Err((super::EffectAuditOutcome::DeniedFuelExhausted, super::EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            }));
        }
        debug_assert!(next_effects <= self.budget.max_effects_per_turn);
        debug_assert!(next_fuel_spent <= self.budget.max_fuel);
        Ok((next_effects, fuel_cost, next_fuel_spent))
    }

    /// Decodes a canonical wire request, dispatches it, and encodes the canonical wire response.
    pub fn dispatch_wire(&mut self, request_bytes: &[u8]) -> Result<alloc::vec::Vec<u8>, super::EffectDispatchError> {
        let request = super::EffectRequest::decode_canonical(request_bytes, self.budget.max_payload_bytes)
            .map_err(super::EffectDispatchError::Codec)?;
        let response = self.dispatch(request)?;
        Ok(response.encode_canonical())
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub const fn turn(&self) -> u64 {
        self.turn
    }

    pub const fn budget(&self) -> super::EffectBudget {
        self.budget
    }

    pub const fn fuel_spent(&self) -> u64 {
        self.fuel_spent
    }

    pub const fn fuel_remaining(&self) -> u64 {
        match self.budget.max_fuel.checked_sub(self.fuel_spent) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn effects_dispatched(&self) -> u32 {
        self.effects_dispatched
    }

    pub fn receipts(&self) -> &[super::EffectAuditReceipt] {
        &self.receipts
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    fn deny(
        &mut self,
        ctx: DispatchContext,
        fuel_charged: u64,
        outcome: super::EffectAuditOutcome,
        error: super::EffectDispatchError,
    ) -> Result<super::EffectResponse, super::EffectDispatchError> {
        self.record_receipt(ctx, None, fuel_charged, outcome);
        Err(error)
    }

    fn record_receipt(
        &mut self,
        ctx: DispatchContext,
        response_ref: Option<alloc::string::String>,
        fuel_charged: u64,
        outcome: super::EffectAuditOutcome,
    ) {
        let sequence = self.next_sequence;
        if let Some(next) = self.next_sequence.checked_add(1) {
            self.next_sequence = next;
        }
        let mut receipt = super::EffectAuditReceipt {
            schema: super::EFFECT_AUDIT_RECEIPT_SCHEMA.to_string(),
            profile_id: super::EFFECT_RUNTIME_PROFILE_ID.to_string(),
            actor_id: self.actor_id.clone(),
            turn: self.turn,
            sequence,
            effect_id: ctx.effect_id,
            capability: ctx.capability,
            request_ref: ctx.request_ref,
            response_ref,
            fuel_charged,
            payload_bytes: ctx.payload_bytes,
            outcome,
            receipt_ref: alloc::string::String::new(),
        };
        receipt.receipt_ref = molten_preserves_core::build::canonical_hash(&receipt.canonical_body());
        debug_assert!(!receipt.receipt_ref.is_empty());
        debug_assert_eq!(receipt.turn, self.turn);
        self.receipts.push(receipt);
    }
}

impl<B: EffectBackend> GuestEffectHost for TypedEffectDispatcher<B> {
    fn invoke_effect(
        &mut self,
        request: super::EffectRequest,
    ) -> Result<super::EffectResponse, super::EffectDispatchError> {
        self.dispatch(request)
    }
}

//! Capability-gated typed effect host dispatcher and deterministic audit receipt recording.

use super::types::EffectBackend;

/// Capability-gated typed effect host dispatcher for SpaceWasm
/// (`molten.wasm.component.effects.v1`).
pub struct TypedEffectDispatcher<B: EffectBackend> {
    actor_id: String,
    turn: u64,
    allowlist: std::collections::BTreeSet<super::types::EffectCapability>,
    budget: super::types::EffectBudget,
    fuel_spent: u64,
    effects_dispatched: u32,
    next_sequence: u32,
    receipts: Vec<super::types::EffectAuditReceipt>,
    backend: B,
}

struct DispatchContext {
    effect_id: String,
    request_ref: String,
    payload_bytes: u64,
}

struct ReceiptDetails {
    capability: Option<super::types::EffectCapability>,
    response_ref: Option<String>,
    fuel_charged: u64,
    payload_bytes: u64,
    outcome: super::types::EffectAuditOutcome,
}

impl<B: EffectBackend> TypedEffectDispatcher<B> {
    pub fn new(
        actor_id: impl Into<String>,
        turn: u64,
        allowed: &[super::types::EffectCapability],
        budget: super::types::EffectBudget,
        backend: B,
    ) -> Result<Self, super::types::EffectDispatchError> {
        budget.validate()?;
        let allowlist = allowed.iter().copied().collect();
        Ok(Self {
            actor_id: actor_id.into(),
            turn,
            allowlist,
            budget,
            fuel_spent: 0,
            effects_dispatched: 0,
            next_sequence: 0,
            receipts: Vec::new(),
            backend,
        })
    }

    pub fn dispatch(
        &mut self,
        request: super::envelope::EffectRequest,
    ) -> Result<super::envelope::EffectResponse, super::types::EffectDispatchError> {
        let encoded_request = request.encode_canonical()?;
        let ctx = DispatchContext {
            effect_id: request.effect_id().to_string(),
            request_ref: molten_preserves_shell::content_ref_from_bytes(&encoded_request),
            payload_bytes: crate::usize_to_u64(encoded_request.len()),
        };

        let Some(capability) = request.required_capability() else {
            self.record_zero_fuel_denial(&ctx, None, super::types::EffectAuditOutcome::DeniedUndeclared)?;
            return Err(super::types::EffectDispatchError::UndeclaredEffect {
                effect_id: ctx.effect_id,
            });
        };

        if !self.allowlist.contains(&capability) {
            self.record_zero_fuel_denial(&ctx, Some(capability), super::types::EffectAuditOutcome::DeniedCapability)?;
            return Err(super::types::EffectDispatchError::CapabilityDenied {
                actor_id: self.actor_id.clone(),
                capability,
            });
        }

        if ctx.payload_bytes > self.budget.max_payload_bytes {
            self.record_zero_fuel_denial(&ctx, Some(capability), super::types::EffectAuditOutcome::DeniedPayloadLimit)?;
            return Err(super::types::EffectDispatchError::PayloadLimitExceeded {
                observed: ctx.payload_bytes,
                max_bytes: self.budget.max_payload_bytes,
            });
        }

        let (next_effects, fuel_cost, next_fuel_spent) = self.check_and_price(&ctx, capability)?;
        self.fuel_spent = next_fuel_spent;
        self.effects_dispatched = next_effects;
        debug_assert!(self.allowlist.contains(&capability));
        debug_assert!(self.fuel_spent <= self.budget.max_fuel);

        match self.backend.execute_effect(&self.actor_id, &request) {
            Ok(response) => self.record_backend_response(&ctx, capability, fuel_cost, response),
            Err(detail) => {
                self.record_receipt(&ctx, ReceiptDetails {
                    capability: Some(capability),
                    response_ref: None,
                    fuel_charged: fuel_cost,
                    payload_bytes: ctx.payload_bytes,
                    outcome: super::types::EffectAuditOutcome::DeniedBackendFailure,
                })?;
                Err(super::types::EffectDispatchError::BackendFailure {
                    effect_id: ctx.effect_id,
                    detail,
                })
            }
        }
    }

    fn record_backend_response(
        &mut self,
        ctx: &DispatchContext,
        capability: super::types::EffectCapability,
        fuel_cost: u64,
        response: super::envelope::EffectResponse,
    ) -> Result<super::envelope::EffectResponse, super::types::EffectDispatchError> {
        let encoded_resp = response.encode_canonical()?;
        let resp_bytes = crate::usize_to_u64(encoded_resp.len());
        if resp_bytes > self.budget.max_payload_bytes {
            self.record_receipt(ctx, ReceiptDetails {
                capability: Some(capability),
                response_ref: None,
                fuel_charged: fuel_cost,
                payload_bytes: resp_bytes,
                outcome: super::types::EffectAuditOutcome::DeniedPayloadLimit,
            })?;
            return Err(super::types::EffectDispatchError::PayloadLimitExceeded {
                observed: resp_bytes,
                max_bytes: self.budget.max_payload_bytes,
            });
        }
        let response_ref = molten_preserves_shell::content_ref_from_bytes(&encoded_resp);
        self.record_receipt(ctx, ReceiptDetails {
            capability: Some(capability),
            response_ref: Some(response_ref),
            fuel_charged: fuel_cost,
            payload_bytes: ctx.payload_bytes,
            outcome: super::types::EffectAuditOutcome::Allowed,
        })?;
        debug_assert!(resp_bytes <= self.budget.max_payload_bytes);
        debug_assert!(!self.receipts.is_empty());
        Ok(response)
    }

    fn check_and_price(
        &mut self,
        ctx: &DispatchContext,
        capability: super::types::EffectCapability,
    ) -> Result<(u32, u64, u64), super::types::EffectDispatchError> {
        let Some(next_effects) = self.effects_dispatched.checked_add(1) else {
            self.record_zero_fuel_denial(ctx, Some(capability), super::types::EffectAuditOutcome::DeniedEffectCount)?;
            return Err(super::types::EffectDispatchError::EffectCountExceeded {
                observed: u32::MAX,
                max_effects: self.budget.max_effects_per_turn,
            });
        };
        if next_effects > self.budget.max_effects_per_turn {
            self.record_zero_fuel_denial(ctx, Some(capability), super::types::EffectAuditOutcome::DeniedEffectCount)?;
            return Err(super::types::EffectDispatchError::EffectCountExceeded {
                observed: next_effects,
                max_effects: self.budget.max_effects_per_turn,
            });
        }

        let payload_fuel = ctx.payload_bytes.div_ceil(64);
        let fuel_remaining = self.fuel_remaining();
        let Some(fuel_cost) = self.budget.fuel_per_effect.checked_add(payload_fuel) else {
            self.record_zero_fuel_denial(ctx, Some(capability), super::types::EffectAuditOutcome::DeniedFuelExhausted)?;
            return Err(super::types::EffectDispatchError::FuelExhausted {
                requested: u64::MAX,
                remaining: fuel_remaining,
            });
        };
        let Some(next_fuel_spent) = self.fuel_spent.checked_add(fuel_cost) else {
            self.record_zero_fuel_denial(ctx, Some(capability), super::types::EffectAuditOutcome::DeniedFuelExhausted)?;
            return Err(super::types::EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        };
        if next_fuel_spent > self.budget.max_fuel {
            self.record_zero_fuel_denial(ctx, Some(capability), super::types::EffectAuditOutcome::DeniedFuelExhausted)?;
            return Err(super::types::EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        }
        debug_assert!(next_effects <= self.budget.max_effects_per_turn);
        debug_assert!(next_fuel_spent <= self.budget.max_fuel);
        Ok((next_effects, fuel_cost, next_fuel_spent))
    }

    pub fn dispatch_wire(&mut self, request_bytes: &[u8]) -> Result<Vec<u8>, super::types::EffectDispatchError> {
        let request = super::envelope::EffectRequest::decode_canonical(request_bytes, self.budget.max_payload_bytes)?;
        let response = self.dispatch(request)?;
        response.encode_canonical()
    }

    pub fn receipts(&self) -> &[super::types::EffectAuditReceipt] {
        &self.receipts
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

    pub const fn budget(&self) -> super::types::EffectBudget {
        self.budget
    }

    fn record_zero_fuel_denial(
        &mut self,
        ctx: &DispatchContext,
        capability: Option<super::types::EffectCapability>,
        outcome: super::types::EffectAuditOutcome,
    ) -> Result<(), super::types::EffectDispatchError> {
        self.record_receipt(ctx, ReceiptDetails {
            capability,
            response_ref: None,
            fuel_charged: 0,
            payload_bytes: ctx.payload_bytes,
            outcome,
        })
    }

    fn record_receipt(
        &mut self,
        ctx: &DispatchContext,
        details: ReceiptDetails,
    ) -> Result<(), super::types::EffectDispatchError> {
        let sequence = self.next_sequence;
        if let Some(next) = self.next_sequence.checked_add(1) {
            self.next_sequence = next;
        }
        let receipt = super::codec::build_audit_receipt(super::codec::ReceiptBuildInput {
            actor_id: &self.actor_id,
            turn: self.turn,
            sequence,
            effect_id: ctx.effect_id.clone(),
            capability: details.capability,
            request_ref: ctx.request_ref.clone(),
            response_ref: details.response_ref,
            fuel_charged: details.fuel_charged,
            payload_bytes: details.payload_bytes,
            outcome: details.outcome,
        })?;
        self.receipts.push(receipt);
        debug_assert!(!self.receipts.is_empty());
        debug_assert_eq!(self.receipts.last().map(|r| r.sequence), Some(sequence));
        Ok(())
    }
}

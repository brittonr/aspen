use alloc::string::ToString;

use crate::guest_sdk::*;

#[derive(Default)]
struct InMemoryBackend {
    kv: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    assertions: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    timers: alloc::vec::Vec<(alloc::string::String, u64)>,
    blobs: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    telemetry: alloc::vec::Vec<(alloc::string::String, u64)>,
    next_handle: u64,
}

impl EffectBackend for InMemoryBackend {
    fn execute_effect(
        &mut self,
        _actor_id: &str,
        request: &EffectRequest,
    ) -> Result<EffectResponse, alloc::string::String> {
        match request {
            EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
            EffectRequest::KvWrite { key, value } => {
                self.kv.insert(key.clone(), value.clone());
                Ok(EffectResponse::Ack)
            }
            EffectRequest::DataspaceAssert { assertion } => {
                self.next_handle += 1;
                let handle = alloc::format!("ds-{}", self.next_handle);
                self.assertions.insert(handle.clone(), assertion.clone());
                Ok(EffectResponse::DataspaceHandle(handle))
            }
            EffectRequest::DataspaceRetract { handle } => {
                self.assertions.remove(handle);
                Ok(EffectResponse::Ack)
            }
            EffectRequest::TimerSchedule { timer_id, delay_ticks } => {
                self.timers.push((timer_id.clone(), *delay_ticks));
                Ok(EffectResponse::Ack)
            }
            EffectRequest::BlobGet { content_ref } => self
                .blobs
                .get(content_ref)
                .cloned()
                .map(EffectResponse::BlobBytes)
                .ok_or_else(|| "blob-not-found".to_string()),
            EffectRequest::BlobPut { payload } => {
                let content_ref = crate::refs::content_ref(payload);
                self.blobs.insert(content_ref.clone(), payload.clone());
                Ok(EffectResponse::BlobStored { content_ref })
            }
            EffectRequest::EmitTelemetry { metric, value } => {
                self.telemetry.push((metric.clone(), *value));
                Ok(EffectResponse::Ack)
            }
            EffectRequest::Unknown { effect_id, .. } => Err(alloc::format!("unknown:{effect_id}")),
        }
    }
}

/// Reference fabric actor demonstrating <30 LOC using the `#![no_std]` guest SDK.
struct CounterActor;

impl FabricActor for CounterActor {
    type State = u64;
    type Input = u64;
    type Output = u64;
    type Error = EffectDispatchError;

    fn actor_name(&self) -> &'static str {
        "counter-actor"
    }

    fn required_capabilities(&self) -> &'static [EffectCapability] {
        &[
            EffectCapability::KvRead,
            EffectCapability::KvWrite,
            EffectCapability::DataspaceAssert,
            EffectCapability::EmitTelemetry,
        ]
    }

    fn handle_turn(
        &mut self,
        state: &mut Self::State,
        delta: Self::Input,
        ctx: &mut GuestContext<'_>,
    ) -> Result<Self::Output, Self::Error> {
        ctx.charge_compute(10)?;
        ctx.reserve_scratch(64)?;
        let prior = ctx.kv_read("count")?.and_then(|b| b.try_into().ok()).map_or(*state, u64::from_le_bytes);
        let next = prior.saturating_add(delta);
        ctx.kv_write("count", next.to_le_bytes().to_vec())?;
        let _handle = ctx.dataspace_assert(next.to_le_bytes().to_vec())?;
        ctx.emit_telemetry("counter.total", next)?;
        *state = next;
        Ok(next)
    }
}

fn decode_resp(bytes: &[u8]) -> Result<EffectResponse, EffectDispatchError> {
    EffectResponse::decode_canonical(bytes, DEFAULT_MAX_EFFECT_PAYLOAD_BYTES).map_err(EffectDispatchError::Codec)
}

fn new_dispatcher(
    actor_id: &str,
    turn: u64,
    caps: &[EffectCapability],
    budget: EffectBudget,
) -> Result<TypedEffectDispatcher<InMemoryBackend>, EffectDispatchError> {
    let allowlist = ActorCapabilityAllowlist::from_capabilities(caps);
    TypedEffectDispatcher::new(actor_id, turn, allowlist, budget, InMemoryBackend::default())
}

#[test]
fn ergonomic_fabric_actor_runs_under_50_loc_with_deterministic_receipts() -> Result<(), EffectDispatchError> {
    let mut actor = CounterActor;
    let caps = actor.required_capabilities();
    let mut dispatcher = new_dispatcher("actor-counter-1", 1, caps, EffectBudget::default())?;
    let mut state = 0u64;
    let outcome = run_actor_turn(&mut actor, &mut state, 7, &mut dispatcher)?;
    assert_eq!((outcome.output, state, outcome.effects_dispatched), (7, 7, 4));
    assert_eq!((outcome.guest_fuel_spent, outcome.guest_memory_used), (10, 64));
    assert_eq!(dispatcher.receipts().len(), 4);
    assert!(dispatcher.receipts().iter().all(|r| r.outcome == EffectAuditOutcome::Allowed));
    assert!(dispatcher.receipts().iter().all(|r| crate::refs::valid_content_ref(&r.receipt_ref)));

    let mut actor2 = CounterActor;
    let mut dispatcher2 = new_dispatcher("actor-counter-1", 1, caps, EffectBudget::default())?;
    let mut state2 = 0u64;
    let _ = run_actor_turn(&mut actor2, &mut state2, 7, &mut dispatcher2)?;
    assert_eq!(dispatcher.receipts(), dispatcher2.receipts());
    Ok(())
}

#[test]
fn dispatcher_fails_closed_on_undeclared_and_denied_capabilities() -> Result<(), EffectDispatchError> {
    let mut dispatcher = new_dispatcher("actor-restricted", 2, &[EffectCapability::KvRead], EffectBudget::default())?;

    let denied = dispatcher.dispatch(EffectRequest::KvWrite {
        key: "k".to_string(),
        value: alloc::vec![1, 2, 3],
    });
    assert_eq!(
        denied,
        Err(EffectDispatchError::CapabilityDenied {
            actor_id: "actor-restricted".to_string(),
            capability: EffectCapability::KvWrite,
        })
    );

    let undeclared = dispatcher.dispatch(EffectRequest::Unknown {
        effect_id: "ambient.shell.exec".to_string(),
        payload: b"rm -rf /".to_vec(),
    });
    assert_eq!(
        undeclared,
        Err(EffectDispatchError::UndeclaredEffect {
            effect_id: "ambient.shell.exec".to_string(),
        })
    );

    assert_eq!(dispatcher.receipts().len(), 2);
    assert_eq!(dispatcher.receipts()[0].outcome, EffectAuditOutcome::DeniedCapability);
    assert_eq!(dispatcher.receipts()[1].outcome, EffectAuditOutcome::DeniedUndeclared);
    assert!(dispatcher.backend().kv.is_empty());
    Ok(())
}

#[test]
fn dispatcher_enforces_payload_count_and_fuel_budgets() -> Result<(), EffectDispatchError> {
    let budget = EffectBudget {
        max_fuel: 600,
        fuel_per_effect: 250,
        max_payload_bytes: 128,
        max_effects_per_turn: 2,
        max_memory_bytes: 512,
    };
    let mut dispatcher = new_dispatcher("actor-budget", 3, &EffectCapability::ALL, budget)?;
    let oversize = dispatcher.dispatch(EffectRequest::BlobPut {
        payload: alloc::vec![0xAA; 256],
    });
    assert!(matches!(oversize, Err(EffectDispatchError::PayloadLimitExceeded { .. })));
    assert!(
        dispatcher
            .dispatch(EffectRequest::EmitTelemetry {
                metric: "m".into(),
                value: 1
            })
            .is_ok()
    );
    assert!(
        dispatcher
            .dispatch(EffectRequest::TimerSchedule {
                timer_id: "t".into(),
                delay_ticks: 5
            })
            .is_ok()
    );
    let over_count = dispatcher.dispatch(EffectRequest::KvRead { key: "k".into() });
    assert!(matches!(over_count, Err(EffectDispatchError::EffectCountExceeded { observed: 3, limit: 2 })));
    let tight_fuel = EffectBudget {
        max_fuel: 300,
        fuel_per_effect: 250,
        max_payload_bytes: 512,
        max_effects_per_turn: 10,
        max_memory_bytes: 512,
    };
    let mut d2 = new_dispatcher("actor-fuel", 4, &EffectCapability::ALL, tight_fuel)?;
    assert!(d2.dispatch(EffectRequest::KvRead { key: "a".into() }).is_ok());
    assert!(matches!(
        d2.dispatch(EffectRequest::KvRead { key: "b".into() }),
        Err(EffectDispatchError::FuelExhausted { .. })
    ));
    Ok(())
}

#[test]
fn canonical_wire_codec_roundtrips_all_effect_variants_and_rejects_unknown_on_dispatch()
-> Result<(), EffectDispatchError> {
    let requests = [
        EffectRequest::KvRead { key: "alpha".into() },
        EffectRequest::KvWrite {
            key: "alpha".into(),
            value: alloc::vec![1, 2, 3],
        },
        EffectRequest::DataspaceAssert {
            assertion: alloc::vec![9, 8],
        },
        EffectRequest::DataspaceRetract { handle: "ds-1".into() },
        EffectRequest::TimerSchedule {
            timer_id: "retry".into(),
            delay_ticks: 42,
        },
        EffectRequest::BlobGet {
            content_ref: crate::refs::content_ref(b"hi"),
        },
        EffectRequest::BlobPut {
            payload: b"hello".to_vec(),
        },
        EffectRequest::EmitTelemetry {
            metric: "ops".into(),
            value: 99,
        },
    ];
    for req in &requests {
        let wire = req.encode_canonical();
        let decoded = EffectRequest::decode_canonical(&wire, DEFAULT_MAX_EFFECT_PAYLOAD_BYTES)
            .map_err(EffectDispatchError::Codec)?;
        assert_eq!(&decoded, req);
    }

    let mut dispatcher = new_dispatcher("actor-wire", 5, &EffectCapability::ALL, EffectBudget::default())?;
    let put_wire = EffectRequest::BlobPut {
        payload: b"aspen".to_vec(),
    }
    .encode_canonical();
    let expected_ref = crate::refs::content_ref(b"aspen");
    assert_eq!(decode_resp(&dispatcher.dispatch_wire(&put_wire)?)?, EffectResponse::BlobStored {
        content_ref: expected_ref.clone()
    });

    let get_wire = EffectRequest::BlobGet {
        content_ref: expected_ref,
    }
    .encode_canonical();
    assert_eq!(decode_resp(&dispatcher.dispatch_wire(&get_wire)?)?, EffectResponse::BlobBytes(b"aspen".to_vec()));

    let bad_wire = EffectRequest::Unknown {
        effect_id: "net.raw_socket".into(),
        payload: alloc::vec![1],
    }
    .encode_canonical();
    assert!(matches!(dispatcher.dispatch_wire(&bad_wire), Err(EffectDispatchError::UndeclaredEffect { .. })));
    Ok(())
}

#[test]
fn fuel_cost_overflow_fails_closed_as_fuel_exhausted() -> Result<(), EffectDispatchError> {
    let budget = EffectBudget {
        max_fuel: u64::MAX,
        fuel_per_effect: u64::MAX,
        max_payload_bytes: 1024,
        max_effects_per_turn: 4,
        max_memory_bytes: 1024,
    };
    let mut dispatcher = new_dispatcher("actor-overflow", 9, &[EffectCapability::KvRead], budget)?;
    let err = dispatcher.dispatch(EffectRequest::KvRead { key: "k".into() });
    assert!(matches!(err, Err(EffectDispatchError::FuelExhausted { .. })));
    assert_eq!(dispatcher.effects_dispatched(), 0);
    assert_eq!(dispatcher.fuel_spent(), 0);
    assert_eq!(dispatcher.receipts().len(), 1);
    assert_eq!(dispatcher.receipts()[0].outcome, EffectAuditOutcome::DeniedFuelExhausted);

    let mut guard = BoundedGuestGuard::from_budget(budget);
    guard.charge_fuel(u64::MAX).map_err(EffectDispatchError::GuestGuard)?;
    assert!(matches!(guard.charge_fuel(1), Err(GuestGuardError::FuelExhausted { .. })));
    Ok(())
}

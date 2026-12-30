//! Unit tests for the SpaceWasm Guest Actor SDK and typed effect dispatcher.

use super::*;
use crate::authority::EffectPort;

#[derive(Default)]
struct MockBackend {
    kv: std::collections::BTreeMap<String, Vec<u8>>,
    telemetry: Vec<(String, u64)>,
}

impl EffectBackend for MockBackend {
    fn execute_effect(&mut self, _actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String> {
        match request {
            EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
            EffectRequest::KvWrite { key, value } => {
                self.kv.insert(key.clone(), value.clone());
                Ok(EffectResponse::Ack)
            }
            EffectRequest::EmitTelemetry { metric, value } => {
                self.telemetry.push((metric.clone(), *value));
                Ok(EffectResponse::Ack)
            }
            EffectRequest::DataspaceAssert { .. } => Ok(EffectResponse::DataspaceHandle("ds-1".into())),
            EffectRequest::DataspaceRetract { .. } | EffectRequest::TimerSchedule { .. } => Ok(EffectResponse::Ack),
            EffectRequest::BlobGet { .. } => Ok(EffectResponse::BlobBytes(Vec::new())),
            EffectRequest::BlobPut { payload } => Ok(EffectResponse::BlobStored {
                content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
            }),
            EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
        }
    }
}

struct MiniKvActor;

impl FabricActor for MiniKvActor {
    type State = u64;
    type Input = u64;
    type Output = u64;
    type Error = EffectDispatchError;

    fn required_capabilities(&self) -> &'static [EffectCapability] {
        &[
            EffectCapability::KvRead,
            EffectCapability::KvWrite,
            EffectCapability::EmitTelemetry,
        ]
    }

    fn handle_turn<B: EffectBackend>(
        &mut self,
        state: &mut Self::State,
        delta: Self::Input,
        ctx: &mut GuestContext<'_, B>,
    ) -> Result<Self::Output, Self::Error> {
        ctx.reserve_memory(128)?;
        let cur = ctx.kv_read("val")?.and_then(|b| b.try_into().ok()).map_or(*state, u64::from_le_bytes);
        let next = cur.saturating_add(delta);
        ctx.kv_write("val", next.to_le_bytes().to_vec())?;
        ctx.emit_telemetry("val.updated", next)?;
        *state = next;
        Ok(next)
    }
}

#[test]
fn spacewasm_effect_port_gates_capabilities_and_emits_audit_receipts() {
    let dispatcher = TypedEffectDispatcher::new(
        "sw-actor-1",
        1,
        &[EffectCapability::KvWrite],
        EffectBudget::default(),
        MockBackend::default(),
    )
    .unwrap();
    let port = SpaceWasmEffectPort::new(dispatcher);

    let write_wire = EffectRequest::KvWrite {
        key: "k".into(),
        value: b"v".to_vec(),
    }
    .encode_canonical()
    .unwrap();
    let reply = port.perform(EFFECT_HOSTCALL_NAME, &write_wire).unwrap();
    let decoded = EffectResponse::decode_canonical(&reply.bytes, 65_536).unwrap();
    assert_eq!(decoded, EffectResponse::Ack);

    // Denied capability maps fail-closed to continuation::Failure::Denied.
    let read_wire = EffectRequest::KvRead { key: "k".into() }.encode_canonical().unwrap();
    assert!(matches!(
        port.perform(EFFECT_HOSTCALL_NAME, &read_wire),
        Err(crate::continuation::Failure::Denied(msg)) if msg.contains("kv.read")
    ));

    // Undeclared hostcall name fails closed.
    assert!(matches!(port.perform("ambient-fs", &write_wire), Err(crate::continuation::Failure::Denied(_))));

    let receipts = port.receipts().unwrap();
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts[0].outcome, EffectAuditOutcome::Allowed);
    assert_eq!(receipts[1].outcome, EffectAuditOutcome::DeniedCapability);
}

#[test]
fn spacewasm_fuel_cost_overflow_fails_closed() {
    let budget = EffectBudget {
        max_fuel: u64::MAX,
        fuel_per_effect: u64::MAX,
        max_payload_bytes: 1024,
        max_effects_per_turn: 4,
        max_memory_bytes: 1024,
    };
    let dispatcher =
        TypedEffectDispatcher::new("sw-overflow", 2, &[EffectCapability::KvRead], budget, MockBackend::default())
            .unwrap();
    let port = SpaceWasmEffectPort::new(dispatcher);
    let read_wire = EffectRequest::KvRead { key: "k".into() }.encode_canonical().unwrap();
    assert!(matches!(
        port.perform(EFFECT_HOSTCALL_NAME, &read_wire),
        Err(crate::continuation::Failure::TotalFuel)
    ));
    let receipts = port.receipts().unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].outcome, EffectAuditOutcome::DeniedFuelExhausted);
}

#[test]
fn spacewasm_mini_actor_runs_cleanly_through_guest_context() {
    let mut actor = MiniKvActor;
    let mut dispatcher = TypedEffectDispatcher::new(
        "sw-mini-1",
        7,
        actor.required_capabilities(),
        EffectBudget::default(),
        MockBackend::default(),
    )
    .unwrap();
    let mut state = 10u64;
    let mut ctx = GuestContext::new(&mut dispatcher);
    let out = actor.handle_turn(&mut state, 5, &mut ctx).unwrap();
    assert_eq!(out, 15);
    assert_eq!(state, 15);
    assert_eq!(dispatcher.receipts().len(), 3);
}

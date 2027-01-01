#![forbid(unsafe_code)]

//! Differential Preserves wire-codec parity tests and full 6-interface `aspen-sdk` exercise.
// r[verify molten.wasm_component.official_aspen_sdk]

extern crate alloc;

use aspen_sdk::contract::ServiceHandler;
use aspen_sdk::wire::PreservesCodec;

#[test]
fn canonical_preserves_wire_codec_matches_host_byte_for_byte() {
    let sample_values = [
        aspen_sdk::preserves::PackedValue::Boolean(false),
        aspen_sdk::preserves::PackedValue::Boolean(true),
        aspen_sdk::preserves::PackedValue::from(0_u64),
        aspen_sdk::preserves::PackedValue::from(42_u64),
        aspen_sdk::preserves::PackedValue::from(-123_456_789_i64),
        aspen_sdk::preserves::PackedValue::string("aspen:fabric@1.0.0"),
        aspen_sdk::preserves::PackedValue::ByteString(b"\x00\x01\xfe\xff".to_vec()),
        aspen_sdk::preserves::PackedValue::symbol("actor-turn"),
        aspen_sdk::preserves::build::record("envelope", vec![
            aspen_sdk::preserves::build::string("actor:alpha"),
            aspen_sdk::preserves::build::u64_value(7),
            aspen_sdk::preserves::build::true_value(),
            aspen_sdk::preserves::build::sequence(vec![
                aspen_sdk::preserves::build::string("k1"),
                aspen_sdk::preserves::build::string("k2"),
            ]),
        ]),
    ];

    for value in &sample_values {
        let sdk_bytes = aspen_sdk::wire::encode_canonical_bytes(value);
        let host_bytes = molten_preserves_core::writer::encode_canonical(value);
        assert_eq!(sdk_bytes, host_bytes, "SDK bytes must match host molten-preserves-core byte-for-byte");

        let sdk_ref = aspen_sdk::wire::canonical_content_ref(&sdk_bytes);
        let host_ref = molten_preserves_core::identity::ContentRef::of_value(value);
        assert_eq!(sdk_ref, host_ref, "BLAKE3 content ref must match host");

        let decoded = aspen_sdk::wire::decode_canonical_bytes(&sdk_bytes, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS);
        assert_eq!(decoded, Ok(value.clone()));
    }

    let typed_opt: Option<u64> = Some(99);
    let opt_bytes = typed_opt.to_canonical_bytes();
    assert_eq!(Option::<u64>::from_canonical_bytes(&opt_bytes), Ok(Some(99)));
    assert_eq!(Option::<u64>::from_canonical_bytes(&None::<u64>.to_canonical_bytes()), Ok(None));

    let typed_vec = vec![String::from("one"), String::from("two")];
    let vec_bytes = typed_vec.to_canonical_bytes();
    assert_eq!(Vec::<String>::from_canonical_bytes(&vec_bytes), Ok(typed_vec));

    let annotated = [0x85_u8, 0x81, 0x81];
    assert!(matches!(
        aspen_sdk::wire::decode_canonical_bytes(&annotated, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS),
        Err(aspen_sdk::wire::CodecError::Decode(_))
    ));
    let trailing = [0x81_u8, 0x81];
    assert!(matches!(
        aspen_sdk::wire::decode_canonical_bytes(&trailing, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS),
        Err(aspen_sdk::wire::CodecError::Decode(_))
    ));
}

#[test]
fn all_six_fabric_interfaces_and_host_error_classes_work_end_to_end() {
    let mut host = aspen_sdk::mock::InMemoryFabricHost::new("actor:ledger", 1_000);
    host.set_call_reply(String::from("pong").to_canonical_bytes());

    let mut ctx = aspen_sdk::turn::ActorContext::new(&mut host);

    assert_eq!(ctx.actor().self_id(), Ok(String::from("actor:ledger")));
    assert!(ctx.actor().send("actor:audit", &String::from("hello")).is_ok());
    let rpc_reply: Result<String, aspen_sdk::fault::ClientError> =
        ctx.actor().call("actor:echo", &String::from("ping"), 500);
    assert_eq!(rpc_reply, Ok(String::from("pong")));

    let fact = String::from("ready:actor:ledger");
    let fact_ref = ctx.dataspace().assert_fact(&fact);
    assert!(fact_ref.is_ok());
    let matches: Result<Vec<String>, aspen_sdk::fault::ClientError> = ctx.dataspace().query_facts(&fact, 8);
    assert_eq!(matches, Ok(vec![fact]));
    if let Ok(ref_id) = fact_ref {
        assert_eq!(ctx.dataspace().retract_fact(&ref_id), Ok(()));
    }

    assert_eq!(ctx.state().get::<u64>("count"), Ok(None));
    let root_after_put = ctx.state().put("count", &42_u64);
    assert!(root_after_put.is_ok());
    assert_eq!(ctx.state().get::<u64>("count"), Ok(Some(42_u64)));
    assert_eq!(ctx.state().checkpoint_root(), root_after_put);
    assert_eq!(ctx.state().delete("count"), Ok(true));
    assert_eq!(ctx.state().delete("count"), Ok(false));

    let blob_ref = ctx.blob().put(b"immutable-snapshot-bytes");
    assert!(blob_ref.is_ok());
    if let Ok(ref_id) = blob_ref {
        assert_eq!(ctx.blob().has(&ref_id), Ok(true));
        assert_eq!(ctx.blob().get(&ref_id), Ok(b"immutable-snapshot-bytes".to_vec()));
        assert_eq!(ref_id, aspen_sdk::preserves::ContentRef::of_bytes(b"immutable-snapshot-bytes"));
    }

    assert_eq!(ctx.clock().logical_now(), Ok(1_000));
    let timer_ref = ctx.clock().schedule_timer(250, &String::from("heartbeat"));
    assert!(timer_ref.is_ok());
    if let Ok(ref_id) = timer_ref {
        assert_eq!(ctx.clock().cancel_timer(&ref_id), Ok(true));
    }

    assert_eq!(ctx.telemetry().emit("turn.complete", &42_u64), Ok(()));
    assert_eq!(host.telemetry_events().len(), 1);
    assert_eq!(host.sent_messages().len(), 2);

    for class in aspen_sdk::fault::HostErrorClass::ALL {
        assert_eq!(aspen_sdk::fault::HostErrorClass::parse_str(class.as_str()), Some(class));
        host.inject_next_fault(aspen_sdk::fault::HostError::new(class, "test-code", "injected fault"));
        let mut fault_ctx = aspen_sdk::turn::ActorContext::new(&mut host);
        let outcome = fault_ctx.clock().logical_now();
        assert!(matches!(outcome, Err(aspen_sdk::fault::ClientError::Host(err)) if err.class == class));
    }
}

struct CounterGuest {
    prefix: String,
}

#[aspen_sdk::actor(name = "counter-guest", interfaces(state, dataspace, blob, time, telemetry))]
impl CounterGuest {
    fn handle(
        &mut self,
        ctx: &mut aspen_sdk::turn::ActorContext<'_>,
        delta: u64,
    ) -> Result<u64, aspen_sdk::fault::ClientError> {
        let current = ctx.state().get::<u64>("count")?.unwrap_or(0);
        let next = current.saturating_add(delta);
        let _root = ctx.state().put("count", &next)?;
        let now_ms = ctx.clock().logical_now()?;
        let _fact = ctx.dataspace().assert_fact(&format!("{}:{next}@{now_ms}", self.prefix))?;
        let _blob = ctx.blob().put(&next.to_canonical_bytes())?;
        ctx.telemetry().emit("counter.updated", &next)?;
        Ok(next)
    }
}

struct HealthService;

#[aspen_sdk::service(name = "health-service", interfaces(actor, time))]
impl HealthService {
    fn handle(
        &mut self,
        ctx: &mut aspen_sdk::turn::ActorContext<'_>,
        _input: (),
    ) -> Result<u64, aspen_sdk::fault::ClientError> {
        ctx.clock().logical_now()
    }
}

#[test]
fn macro_annotated_actor_and_service_execute_via_canonical_preserves_invoke() {
    assert_eq!(CounterGuest::DESCRIPTOR.name, "counter-guest");
    assert_eq!(CounterGuest::DESCRIPTOR.kind, aspen_sdk::contract::ComponentKind::Actor);
    assert_eq!(CounterGuest::DESCRIPTOR.required_interfaces, &[
        aspen_sdk::contract::FabricInterface::State,
        aspen_sdk::contract::FabricInterface::Dataspace,
        aspen_sdk::contract::FabricInterface::Blob,
        aspen_sdk::contract::FabricInterface::Time,
        aspen_sdk::contract::FabricInterface::Telemetry,
    ]);

    let mut host = aspen_sdk::mock::InMemoryFabricHost::new("actor:counter", 5_000);
    let mut actor = CounterGuest {
        prefix: String::from("ctr"),
    };
    let mut ctx = aspen_sdk::turn::ActorContext::new(&mut host);

    let first_reply = actor.invoke_canonical(&mut ctx, &3_u64.to_canonical_bytes());
    assert_eq!(first_reply, Ok(3_u64.to_canonical_bytes()));

    let second_reply = actor.invoke_canonical(&mut ctx, &4_u64.to_canonical_bytes());
    assert_eq!(second_reply, Ok(7_u64.to_canonical_bytes()));

    assert!(actor.invoke_canonical(&mut ctx, &[0x85, 0x81, 0x81]).is_err());

    let mut service = HealthService;
    assert_eq!(service.service_descriptor().kind, aspen_sdk::contract::ComponentKind::Service);
    let health_reply = service.invoke_canonical(&mut ctx, &().to_canonical_bytes());
    assert_eq!(health_reply, Ok(5_000_u64.to_canonical_bytes()));
}

#![forbid(unsafe_code)]

//! Six-interface `aspen-sdk` actor replay determinism and closed host-error taxonomy tests.
// r[verify molten.wasm_component.official_aspen_sdk]

extern crate alloc;

use aspen_sdk::wire::PreservesCodec;

struct LedgerActor;

#[aspen_sdk::actor(name = "property-ledger", interfaces(dataspace, actor, state, blob, time, telemetry))]
impl LedgerActor {
    fn handle(
        &mut self,
        ctx: &mut aspen_sdk::turn::ActorContext<'_>,
        delta: u64,
    ) -> Result<u64, aspen_sdk::fault::ClientError> {
        let self_id = ctx.actor().self_id()?;
        let now_ms = ctx.clock().logical_now()?;
        let next = ctx.state().get::<u64>("balance")?.unwrap_or(0).saturating_add(delta);
        let root = ctx.state().put("balance", &next)?;
        let blob_ref = ctx.blob().put(&next.to_canonical_bytes())?;
        let fact = format!("{self_id}:{next}:{}:{}:{now_ms}", root.as_str(), blob_ref.as_str());
        let _fact_ref = ctx.dataspace().assert_fact(&fact)?;
        let _timer_ref = ctx.clock().schedule_timer(500, &next)?;
        let _msg_ref = ctx.actor().send("actor:sink", &next)?;
        ctx.telemetry().emit("ledger.step", &next)?;
        Ok(next)
    }
}

#[test]
fn six_interface_actor_replay_determinism_and_error_taxonomy_property() {
    let steps = [1_u64, 5, 13, 0, 42, 99];
    let mut host_a = aspen_sdk::mock::InMemoryFabricHost::new("actor:ledger", 10_000);
    let mut host_b = aspen_sdk::mock::InMemoryFabricHost::new("actor:ledger", 10_000);
    let mut actor_a = LedgerActor;
    let mut actor_b = LedgerActor;

    let mut expected_total = 0_u64;
    for delta in steps {
        expected_total = expected_total.saturating_add(delta);
        let input = delta.to_canonical_bytes();
        let out_a = actor_a.invoke_canonical(&mut aspen_sdk::turn::ActorContext::new(&mut host_a), &input);
        let out_b = actor_b.invoke_canonical(&mut aspen_sdk::turn::ActorContext::new(&mut host_b), &input);
        assert_eq!(out_a, Ok(expected_total.to_canonical_bytes()));
        assert_eq!(out_a, out_b, "identical turn sequences must yield byte-identical output");
    }

    assert_eq!(host_a.sent_messages(), host_b.sent_messages());
    assert_eq!(host_a.sent_messages().len(), 6);
    assert_eq!(host_a.telemetry_events(), host_b.telemetry_events());
    assert_eq!(host_a.telemetry_events().len(), 6);
    // `delta == 0` re-emits the same content-addressed fact and timer as the prior step -> 5 distinct
    // entries.
    assert_eq!(host_a.assertion_count(), 5);
    assert_eq!(host_a.assertion_count(), host_b.assertion_count());
    assert_eq!(host_a.timer_count(), 5);
    assert_eq!(host_a.timer_count(), host_b.timer_count());

    let root_a = aspen_sdk::turn::ActorContext::new(&mut host_a).state().checkpoint_root();
    let root_b = aspen_sdk::turn::ActorContext::new(&mut host_b).state().checkpoint_root();
    assert_eq!(root_a, root_b, "identical turns must converge to identical checkpoint root");

    let divergent_out =
        actor_b.invoke_canonical(&mut aspen_sdk::turn::ActorContext::new(&mut host_b), &1_u64.to_canonical_bytes());
    assert_eq!(divergent_out, Ok(expected_total.saturating_add(1).to_canonical_bytes()));
    assert_ne!(root_a, aspen_sdk::turn::ActorContext::new(&mut host_b).state().checkpoint_root());

    for class in aspen_sdk::fault::HostErrorClass::ALL {
        assert_eq!(aspen_sdk::fault::HostErrorClass::parse_str(class.as_str()), Some(class));
        assert_eq!(aspen_sdk::fault::HostErrorClass::parse_str("unknown-class"), None);
        host_a.inject_next_fault(aspen_sdk::fault::HostError::new(class, "prop-fault", "injected"));
        let typed_outcome = actor_a.handle(&mut aspen_sdk::turn::ActorContext::new(&mut host_a), 1);
        assert!(matches!(typed_outcome, Err(aspen_sdk::fault::ClientError::Host(err)) if err.class == class));

        host_a.inject_next_fault(aspen_sdk::fault::HostError::new(class, "prop-fault", "injected"));
        let canon_outcome =
            actor_a.invoke_canonical(&mut aspen_sdk::turn::ActorContext::new(&mut host_a), &1_u64.to_canonical_bytes());
        assert!(matches!(canon_outcome, Err(err) if err.contains(class.as_str())));
    }
}

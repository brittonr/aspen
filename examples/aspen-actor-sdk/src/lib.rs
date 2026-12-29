#![no_std]
#![forbid(unsafe_code)]

//! Reference `<50 LOC` stateful Aspen Fabric actor exercising all 6 `aspen:fabric@1.0.0` interfaces.
// r[impl molten.wasm_component.official_aspen_sdk]

extern crate alloc;

use alloc::format;
use alloc::string::String;

use aspen_sdk::ActorContext;
use aspen_sdk::PreservesCodec;
use aspen_sdk::SdkError;

/// Stateful counter actor backed by canonical Preserves state, dataspace, blob, time, actor, and telemetry.
#[derive(Default)]
pub struct CounterActor;

#[aspen_sdk::actor(
    name = "reference-counter",
    interfaces(dataspace, actor, state, blob, time, telemetry)
)]
impl CounterActor {
    pub fn handle(&mut self, ctx: &mut ActorContext<'_>, delta: u64) -> Result<u64, SdkError> {
        let self_id = ctx.actor().self_id()?;
        let now_ms = ctx.clock().logical_now()?;
        let next = ctx.state().get::<u64>("count")?.unwrap_or(0).saturating_add(delta);
        let state_root = ctx.state().put("count", &next)?;
        let snapshot_ref = ctx.blob().put(&next.to_canonical_bytes())?;
        let fact = format!("counter:{self_id}:{next}:{}:{}:{now_ms}", state_root.as_str(), snapshot_ref.as_str());
        let _fact_ref = ctx.dataspace().assert_fact(&fact)?;
        let _timer_ref = ctx.clock().schedule_timer(1_000, &next)?;
        let _envelope = ctx.actor().send("actor:audit", &String::from(state_root.as_str()))?;
        ctx.telemetry().emit("reference_counter.step", &next)?;
        Ok(next)
    }
}

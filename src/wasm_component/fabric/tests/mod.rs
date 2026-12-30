//! Positive and planted negative verification suites for `molten.wasm.component.fabric.v1`.
// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]

mod adapter;
mod hegelbudget;
mod hegelprops;
mod helpers;
mod liveruntime;
mod replay;

pub(super) use self::helpers::*;

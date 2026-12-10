//! Retired Wasmtime 33 `component-rpc` pilot profile identifiers denied fail-closed.

/// Retired Wasmtime 33 wRPC pilot profile identifiers permanently denied with zero fallback.
pub const RPC_PROFILES: &[&str] = &[
    "molten.component-rpc.hello.v1",
    "molten-wrpc-wasmtime33-unary-sync-v1",
    "molten-wrpc-wasmtime33-otel-tracing-v1",
];

/// Denies any retired Wasmtime 33 `component-rpc` pilot profile identifier fail-closed with zero
/// silent fallback.
// r[impl molten.component_rpc.profile]
// r[impl molten.component_rpc.validation]
pub fn reject_rpc_profile(profile_id: &str) -> super::model::Result<()> {
    if RPC_PROFILES.contains(&profile_id) {
        return Err(super::model::Denial::from_blockers(alloc::vec![alloc::format!(
            "component-rpc profile {profile_id} was retired with Wasmtime 33 and is denied fail-closed"
        )]));
    }
    Ok(())
}

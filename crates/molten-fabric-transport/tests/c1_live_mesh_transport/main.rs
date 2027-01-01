//! C1 (`upgrade-multiplexed-iroh-mesh-transport`) distinct-process live socket
//! positive and planted-negative integration tests over `molten/mesh-pool/2` and
//! `molten-iroh-mesh-relay-v1`, emitting canonical BLAKE3-verified JSON receipts.

#![feature(register_tool)]
#![register_tool(octet)]
// r[verify molten.fabric_transport.pooled_multiplexed_mesh]
// r[verify molten.fabric_transport.bounded_concurrent_ingress]
// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]
#![forbid(unsafe_code)]

mod negative;
mod positive;
mod routing;
mod support;
#[path = "child.rs"]
mod worker;

/// Distinct OS child process entrypoint launched by parent tests via `current_exe()`.
/// Returns `Ok(())` immediately when invoked without the explicit child-config env var.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c1_distinct_process_server_role() -> support::TestResult<()> {
    let Some(cfg_path) = std::env::var_os(worker::CHILD_CONFIG_ENV) else {
        return Ok(());
    };
    worker::run_child_server(&std::path::PathBuf::from(cfg_path)).await
}

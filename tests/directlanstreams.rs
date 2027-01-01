//! Aspen's direct-stream qualification uses separate processes and real protected Unix sockets.
//! By default every role runs on this host: explicit loopback, or the explicit local unicast IP in
//! MOLTEN_TEST_DIRECT_LAN_IP. That does not qualify two-host transport. The ignored
//! `direct_stream_two_host_qualification` runs the same cases between two real LAN hosts only when
//! MOLTEN_DIRECT_STREAM_TWO_HOST names explicit settings (see docs/direct-lan-streaming.md).
//! Neither mode qualifies the external Kiln/Cloud Hypervisor cohort.

#![feature(register_tool)]
#![register_tool(octet)]
#![cfg(unix)]

#[path = "src/test/support.rs"]
mod test_support;

use std::os::unix::fs::PermissionsExt;

use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

const CHILD_ROLE: &str = "direct_stream_child_role";
const CONFIG_ENV: &str = "MOLTEN_DIRECT_STREAM_CHILD_CONFIG";
const POLL: std::time::Duration = std::time::Duration::from_millis(10);
const CHILD_BUDGET: std::time::Duration = std::time::Duration::from_secs(20);
const MAX_ARTIFACT_BYTES: u64 = 65_536;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

include!("fixtures/direct-lan-streams/process.rs");
include!("fixtures/direct-lan-streams/evidence.rs");
include!("fixtures/direct-lan-streams/placement/site.rs");
include!("fixtures/direct-lan-streams/placement/case.rs");

#[path = "fixtures/direct-lan-streams/cancellation.rs"]
mod cancellation;
#[path = "fixtures/direct-lan-streams/config.rs"]
mod config;
#[path = "fixtures/direct-lan-streams/raw.rs"]
mod raw;
#[path = "fixtures/direct-lan-streams/role.rs"]
mod role;
#[path = "fixtures/direct-lan-streams/service.rs"]
mod service;
#[path = "fixtures/direct-lan-streams/twohost/mod.rs"]
mod twohost;

fn atomic_value(path: &std::path::Path, value: &preserves::IOValue) -> TestResult {
    let temporary = path.with_extension("pending");
    std::fs::write(&temporary, molten::codec::canonical_bytes(value)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn read_endpoint(path: &std::path::Path) -> TestResult<molten::fabric_transport::Endpoint> {
    let bytes = std::fs::read(path)?;
    let value = molten::codec::parse_canonical_bytes(&bytes)?;
    assert_eq!(molten::codec::canonical_bytes(&value)?, bytes);
    Ok(molten::fabric_transport::parse_endpoint(&value)?)
}

fn write_config(config: &config::RoleConfig) -> TestResult<std::path::PathBuf> {
    let path = config.root.join(format!("{}-{}.json", config.role, config.generation));
    std::fs::write(&path, serde_json::to_vec(config)?)?;
    Ok(path)
}

fn assert_native_output(path: &std::path::Path) -> TestResult {
    let bytes = std::fs::read(path)?;
    assert!(!bytes.is_empty());
    assert!(bytes.len() as u64 <= MAX_ARTIFACT_BYTES);
    let value = molten::codec::parse_canonical_bytes(&bytes)?;
    assert_eq!(molten::codec::canonical_bytes(&value)?, bytes);
    assert!(value.collect_simple_record("fabric-direct-stream-evidence-v1", Some(31)).is_some());
    let text = molten::codec::to_text(&value)?;
    assert!(!text.contains(std::str::from_utf8(config::REQUEST)?));
    assert!(!text.contains(std::str::from_utf8(config::RESPONSE)?));
    assert!(!text.contains("service.sock"));
    assert!(text.contains("not-two-host-qualification"));
    assert!(text.contains("not-kiln-or-vm-migration-qualification"));
    Ok(())
}

// This entrypoint never derives authority or default configuration from the ambient host.
#[test]
#[ignore = "role entrypoint: launched only by the parent with explicit provisioned configuration"]
fn direct_stream_child_role() -> TestResult {
    let path = std::env::var_os(CONFIG_ENV).ok_or("missing explicit direct stream role configuration")?;
    let metadata = std::fs::metadata(&path)?;
    if !metadata.is_file() || metadata.len() > MAX_ARTIFACT_BYTES {
        return Err("invalid explicit role configuration type or size".into());
    }
    let config = serde_json::from_slice::<config::RoleConfig>(&std::fs::read(path)?)?;
    match config.role.as_str() {
        "identity" => twohost::identity::run_role(&config),
        "listener" | "client" | "raw" => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(role::run(config, std::time::Instant::now)),
        _ => Err("unknown direct stream child role".into()),
    }
}

macro_rules! qualification_case {
    ($name:ident, $case:literal) => {
        // r[verify molten.fabric_transport.direct_lan]
        // r[verify molten.fabric_transport.direct_stream_bounds]
        #[test]
        fn $name() -> TestResult {
            let bind_ip = match std::env::var("MOLTEN_TEST_DIRECT_LAN_IP") {
                Ok(value) => value.parse::<std::net::IpAddr>()?,
                Err(std::env::VarError::NotPresent) => std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                Err(error) => return Err(error.into()),
            };
            let evidence_dir = std::env::var_os("MOLTEN_DIRECT_STREAM_EVIDENCE_DIR").map(std::path::PathBuf::from);
            run_case($case, &Placement::same_host(bind_ip), evidence_dir.as_deref()).map(drop)
        }
    };
}

qualification_case!(direct_stream_separate_process_protected_consumer_roundtrip, "positive");
qualification_case!(direct_stream_wrong_authenticated_peer_never_opens_protected_socket, "wrong-peer");
qualification_case!(direct_stream_stale_operation_generation_never_opens_protected_socket, "stale");
qualification_case!(direct_stream_revocation_fences_already_open_operation, "revoked");
qualification_case!(direct_stream_unsupported_alpn_never_opens_protected_socket, "alpn");
qualification_case!(direct_stream_resource_scope_denial_never_opens_protected_socket, "scope");
qualification_case!(direct_stream_oversized_prefix_denies_without_payload, "over-bound");
qualification_case!(direct_stream_partial_header_obeys_idle_deadline, "slow");
qualification_case!(direct_stream_authenticated_disconnect_is_terminal, "disconnect");
qualification_case!(direct_stream_lost_ack_preserves_consumed_byte_uncertainty, "ack-loss");
qualification_case!(direct_stream_restart_does_not_replay_stale_operation, "restart");
qualification_case!(direct_stream_cancel_before_open_is_terminal, "cancel");
qualification_case!(direct_stream_drained_listener_refuses_new_operation, "drain");
qualification_case!(direct_stream_concurrent_transfer_refuses_second_connection, "concurrent");
qualification_case!(direct_stream_saturated_receiver_preserves_control_admission_and_bulk_delivery, "queue-saturation");

// r[verify molten.fabric_transport.direct_lan]
#[tokio::test]
async fn direct_stream_crossed_listener_context_denies_before_binding() -> TestResult {
    let placement = Placement::same_host(std::net::Ipv4Addr::LOCALHOST.into());
    crossed_context(placement.listener_config("crossed-context", std::path::Path::new("")), std::time::Instant::now)
        .await
}

// Reproduces the 2026-11-29 two-host queue-saturation failure on loopback: the client's protected
// socket path exceeds the Unix socket address limit, so the client exits before dialing while the
// listener waits in accept until its 16 s total deadline. The parent must report the client's own
// failure while the listener still waits, not the listener's later Timeout.
#[test]
fn direct_stream_saturation_reports_client_exit_before_listener_deadline() -> TestResult {
    let workspace = test_support::process_workspace("direct-stream-saturation-client-exit")?;
    let placement = Placement::same_host(std::net::Ipv4Addr::LOCALHOST.into());
    let listener_config = placement.listener_config("queue-saturation", &workspace);
    let mut listener = OwnedChild::spawn(&write_config(&listener_config)?, workspace.join("listener.log"), &workspace)?;
    listener.await_file(&workspace.join("handoff.preserves"))?;
    let mut client_root = workspace.join("client");
    while std::os::unix::net::SocketAddr::from_pathname(role::socket_path(&client_root, true, 1)).is_ok() {
        client_root.push("padding");
    }
    std::fs::create_dir_all(&client_root)?;
    std::fs::copy(workspace.join("handoff.preserves"), client_root.join("handoff.preserves"))?;
    let mut client_config = placement.client_config(&listener_config, client_root);
    client_config.role = "client".to_owned();
    let mut client = OwnedChild::spawn(&write_config(&client_config)?, workspace.join("client.log"), &workspace)?;
    let error = match saturate(&workspace, &ClientSite::Local, &client_config, &mut listener, &mut client) {
        Ok(()) => return Err("saturation proceeded without a client protected socket".into()),
        Err(error) => error.to_string(),
    };
    assert!(error.starts_with("peer role exited before artifact"), "{error}");
    assert!(error.contains("SUN_LEN"), "client did not fail on its protected socket address: {error}");
    assert!(listener.child.try_wait()?.is_none(), "client exit was reported only after the listener deadline");
    Ok(())
}

// Runs the sixteen cases between two real hosts and writes a run manifest. Without explicit
// settings it fails rather than passing vacuously; it never falls back to same-host execution.
// r[verify molten.fabric_transport.direct_lan]
// r[verify molten.fabric_transport.direct_stream_bounds]
#[test]
#[ignore = "two-host qualification: needs two operator-designated LAN hosts named by MOLTEN_DIRECT_STREAM_TWO_HOST"]
fn direct_stream_two_host_qualification() -> TestResult {
    let settings = std::env::var_os(twohost::SETTINGS_ENV).ok_or("two-host mode needs explicit settings")?;
    let shell = twohost::Shell {
        temp_dir: std::env::temp_dir(),
        home: std::env::var_os("HOME").map(std::path::PathBuf::from),
        monotonic: std::time::Instant::now,
        wall: std::time::SystemTime::now,
    };
    twohost::run(std::path::Path::new(&settings), &shell)
}

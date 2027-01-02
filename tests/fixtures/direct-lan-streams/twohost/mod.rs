//! Two-host mode: the same qualification cases with the listener on this host and the client/raw
//! peers on an explicitly named second LAN host, each holding only its own key. Selected only by
//! `SETTINGS_ENV`.

use crate::*;

#[path = "identity.rs"]
pub mod identity;
#[path = "manifest.rs"]
pub mod manifest;
#[path = "remote.rs"]
pub mod remote;
#[path = "settings.rs"]
pub mod settings;
#[path = "socket_tests.rs"]
mod socket_tests;
#[path = "tests.rs"]
mod tests;

pub const SETTINGS_ENV: &str = "MOLTEN_DIRECT_STREAM_TWO_HOST";

/// The separate-process cases of the same-host suite, in its order. `crossed-context` runs after
/// them.
pub const PROCESS_CASES: [&str; 15] = [
    "positive",
    "wrong-peer",
    "stale",
    "revoked",
    "alpn",
    "scope",
    "over-bound",
    "slow",
    "disconnect",
    "ack-loss",
    "restart",
    "cancel",
    "drain",
    "concurrent",
    "queue-saturation",
];

/// Process environment and clocks, captured by the test entrypoint and passed in explicitly.
pub struct Shell {
    pub temp_dir: std::path::PathBuf,
    pub home: Option<std::path::PathBuf>,
    pub monotonic: fn() -> std::time::Instant,
    pub wall: fn() -> std::time::SystemTime,
}

/// What the parent observed of both hosts and every case.
pub struct Qualified {
    pub listener: identity::HostObservation,
    pub client: identity::HostObservation,
    pub cases: Vec<manifest::CaseRecord>,
}

pub fn run(settings_path: &std::path::Path, shell: &Shell) -> TestResult {
    let settings = settings::load(settings_path)?;
    let started_ms = unix_ms((shell.wall)())?;
    let run_id = format!("two-host-{started_ms}-{}", std::process::id());
    let control = test_support::process_workspace("direct-stream-two-host")?;
    // The client-side run directory carries only this parent's pid, not the full run id, so the
    // protected sockets below it keep room under the Unix socket address limit.
    let remote = remote::ClientHost::connect(&settings, &control, &format!("run-{}", std::process::id()))?;
    let outcome = qualify(&settings, &remote, &control, shell).and_then(|qualified| {
        manifest::write(&manifest::Run {
            settings: &settings,
            run_id: &run_id,
            listener: &qualified.listener,
            client: &qualified.client,
            cases: &qualified.cases,
            started_ms,
            finished_ms: unix_ms((shell.wall)())?,
        })?;
        Ok(qualified.cases)
    });
    // The client-side run root is task-owned scratch: remove it whether or not the run passed.
    let cleanup = remote.remove_run_root();
    let cases = outcome?;
    cleanup?;
    let failed = cases.iter().filter(|case| !case.is_passed()).count();
    if failed != 0 {
        return Err(format!("{failed} of {} two-host cases failed; see {}", cases.len(), manifest::FILE).into());
    }
    debug_assert_eq!(failed, 0);
    debug_assert!(!cases.is_empty());
    Ok(())
}

/// Observes both hosts, then runs every case; a failed case is recorded rather than ending the run.
fn qualify(
    settings: &settings::RunSpec,
    remote: &remote::ClientHost,
    control: &std::path::Path,
    shell: &Shell,
) -> TestResult<Qualified> {
    let listener = identity::observe(&settings.listener_key)?;
    let client = observe_client(remote, settings, control)?;
    identity::require_distinct(&listener, &client)?;
    std::fs::create_dir(&settings.evidence_dir)?;
    let identities = config::Identities {
        listener: listener.endpoint_id.clone(),
        client: client.endpoint_id.clone(),
    };
    let placement = Placement {
        listener_ip: settings.listener_ip,
        listener_port: settings.listener_port,
        client_ip: settings.client_ip,
        listener_secret: Some(settings.listener_key.clone()),
        client_secret: Some(settings.client_key.clone()),
        identities: Some(identities.clone()),
        remote: Some(remote),
    };
    let redactions = redactions(settings, shell, &listener, &client);
    let mut cases = Vec::with_capacity(PROCESS_CASES.len().saturating_add(1));
    for case in PROCESS_CASES {
        let started = (shell.monotonic)();
        let outcome = contained(|| run_case(case, &placement, Some(&settings.evidence_dir)));
        let wall_ms = elapsed_ms(started, (shell.monotonic)())?;
        cases.push(manifest::CaseRecord::observe(case, outcome, wall_ms, &identities, &redactions));
    }
    let started = (shell.monotonic)();
    let crossed = contained(|| {
        let config = placement.listener_config("crossed-context", std::path::Path::new(""));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(crossed_context(config, shell.monotonic))?;
        Ok(CaseArtifacts::default())
    });
    let wall_ms = elapsed_ms(started, (shell.monotonic)())?;
    cases.push(manifest::CaseRecord::observe("crossed-context", crossed, wall_ms, &identities, &redactions));
    debug_assert_eq!(cases.len(), PROCESS_CASES.len().saturating_add(1));
    debug_assert_ne!(listener.endpoint_id, client.endpoint_id);
    Ok(Qualified {
        listener,
        client,
        cases,
    })
}

/// Runs the identity role on the client host with only that host's secret path.
fn observe_client(
    remote: &remote::ClientHost,
    settings: &settings::RunSpec,
    control: &std::path::Path,
) -> TestResult<identity::HostObservation> {
    let root = remote.case_root("identity")?;
    let config = config::RoleSpec {
        role: "identity".to_owned(),
        case: "identity".to_owned(),
        root: root.clone(),
        generation: 1,
        client_generation: 1,
        bind_ip: settings.client_ip,
        bind_port: 0,
        secret_path: Some(settings.client_key.clone()),
        identities: None,
    };
    let mut child = remote.spawn_role(&config, &root, control.join("identity.log"))?;
    child.finish()?;
    identity::HostObservation::parse(&remote.read(&root.join(identity::FILE))?)
}

/// A failing or panicking case is recorded in the manifest instead of ending the run.
fn contained(case: impl FnOnce() -> TestResult<CaseArtifacts>) -> TestResult<CaseArtifacts> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(case)) {
        Ok(outcome) => outcome,
        Err(panic) => {
            let message = match (panic.downcast_ref::<&str>(), panic.downcast_ref::<String>()) {
                (Some(text), _) => (*text).to_owned(),
                (None, Some(text)) => text.clone(),
                (None, None) => "non-text panic payload".to_owned(),
            };
            Err(format!("case panicked: {message}").into())
        }
    }
}

/// Host-local paths, host names and LAN addresses that must not reach published evidence (see
/// CONTRIBUTING.md, "Publishing evidence"), longest first so nested paths keep their own label.
fn redactions(
    settings: &settings::RunSpec,
    shell: &Shell,
    listener: &identity::HostObservation,
    client: &identity::HostObservation,
) -> Vec<(String, &'static str)> {
    let text = |path: &std::path::Path| path.display().to_string();
    let mut redactions = vec![
        (text(&settings.remote_binary), "<client-binary>"),
        (text(&settings.remote_root), "<client-root>"),
        (text(&settings.listener_key), "<listener-key>"),
        (text(&settings.client_key), "<client-key>"),
        (text(&settings.evidence_dir), "<evidence-dir>"),
        (text(&shell.temp_dir), "<tmp>"),
        (settings.listener_ip.to_string(), "<listener-ip>"),
        (settings.client_ip.to_string(), "<client-ip>"),
        (settings.remote_ssh_target.clone(), "<client-ssh-target>"),
        (listener.hostname.clone(), "<listener-host>"),
        (client.hostname.clone(), "<client-host>"),
    ];
    if let Some(home) = &shell.home {
        redactions.push((text(home), "<home>"));
    }
    redactions.sort_by_key(|(needle, _)| std::cmp::Reverse(needle.len()));
    debug_assert!(redactions.len() >= 11);
    debug_assert!(redactions.windows(2).all(|pair| pair[0].0.len() >= pair[1].0.len()));
    redactions
}

fn elapsed_ms(started: std::time::Instant, finished: std::time::Instant) -> TestResult<u64> {
    Ok(u64::try_from(finished.saturating_duration_since(started).as_millis())?)
}

fn unix_ms(time: std::time::SystemTime) -> TestResult<u64> {
    Ok(u64::try_from(time.duration_since(std::time::UNIX_EPOCH)?.as_millis())?)
}

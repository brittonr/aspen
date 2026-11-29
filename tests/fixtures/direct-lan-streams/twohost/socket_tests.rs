use crate::*;

/// Client-host run directory of the failed 2026-11-29 run, with its home renamed to one of the
/// same length: only the queue-saturation client socket exceeded the Unix socket address limit.
const FAILED_RUN_ROOT: &str = "/home/operator/aspen-two-host/runs/two-host-1795977673845-2144595";
const RUNBOOK_REMOTE_ROOT: &str = "/home/operator/aspen-two-host/runs";

#[test]
fn two_host_socket_preflight_refuses_the_failed_run_layout() {
    let error = match twohost::remote::check_socket_paths(std::path::Path::new(FAILED_RUN_ROOT)) {
        Ok(()) => panic!("a run root whose queue-saturation client socket cannot bind passed the preflight"),
        Err(error) => error.to_string(),
    };
    assert!(error.starts_with("two-host-socket-path-too-long"), "{error}");
    assert!(error.contains("the queue-saturation client socket path is 111 bytes"), "{error}");
    let socket = role::socket_path(&std::path::Path::new(FAILED_RUN_ROOT).join("wrong-peer"), true, 1);
    assert!(
        std::os::unix::net::SocketAddr::from_pathname(socket).is_ok(),
        "the longest passing socket-owning case of that run must still fit"
    );
}

#[test]
fn two_host_socket_preflight_admits_the_compact_runbook_layout() -> TestResult {
    // The parent names its client-side run directory `run-<pid>`; Linux pids stay below 2^22.
    for run_dir in ["run-1", "run-2144595", "run-4194304"] {
        twohost::remote::check_socket_paths(&std::path::Path::new(RUNBOOK_REMOTE_ROOT).join(run_dir))?;
    }
    Ok(())
}

#[test]
fn two_host_socket_preflight_refuses_an_overlong_remote_root() {
    let root = std::path::Path::new("/").join("r".repeat(64)).join("run-2144595");
    let error = twohost::remote::check_socket_paths(&root).err().map(|error| error.to_string()).unwrap_or_default();
    assert!(error.starts_with("two-host-socket-path-too-long: the positive client socket path"), "{error}");
}

fn run_probe(path: &std::path::Path) -> TestResult<std::process::Output> {
    Ok(std::process::Command::new("sh").arg("-c").arg(twohost::remote::probe_script(path)?).output()?)
}

// The 2026-11-29 rerun reached the producer-blocked probe, whose `if ... fi` script the client
// user's fish login shell rejected with status 127. The probe now uses `test || exit; head`, which
// POSIX sh (here) and fish (checked on the client host) both run.
#[test]
fn two_host_artifact_probe_reports_present_and_absent_without_compound_syntax() -> TestResult {
    let workspace = test_support::process_workspace("two-host-artifact-probe")?;
    let present = workspace.join("producer-blocked");
    std::fs::write(&present, b"local-write-would-block")?;
    let output = run_probe(&present)?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"local-write-would-block");
    for absent in [workspace.join("producer-finished"), workspace.to_path_buf()] {
        let output = run_probe(&absent)?;
        assert_eq!(output.status.code(), Some(3), "a missing or non-regular artifact must read as absent");
        assert!(output.stdout.is_empty());
    }
    Ok(())
}

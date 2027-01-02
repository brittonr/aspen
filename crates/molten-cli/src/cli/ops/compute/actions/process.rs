//! Child-process cgroup enrollment, bounded pipe capture, and monotonic-TTL termination for
//! `molten compute exec`.

use std::io::Read as _;

/// Maximum captured stdout/stderr bytes per stream when `--json` is enabled (64 KiB).
const MAX_EXEC_CAPTURE_BYTES: usize = 65_536;
/// Poll interval while waiting for child exit against remaining lease TTL.
const EXEC_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(10);

pub(super) fn spawn_bounded_reader(pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let limit_bytes = u64::try_from(MAX_EXEC_CAPTURE_BYTES).unwrap_or(65_536);
        if let Err(err) = pipe.take(limit_bytes).read_to_end(&mut buf) {
            eprintln!("warning: compute exec pipe read failed: {err}");
        }
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn is_esrch_enrollment_after_fast_exit(
    err: &molten_node_host::error::Failure,
    child: &mut std::process::Child,
) -> bool {
    let is_exited = matches!(child.try_wait(), Ok(Some(_)));
    if !is_exited {
        return false;
    }
    // On real kernel cgroupfs, writing an already-exited PID to `cgroup.procs` fails with ESRCH.
    let msg = err.to_string();
    msg.contains("No such process") || msg.contains("os error 3")
}

pub(super) fn enroll_child_cgroup(
    cgroup_root: Option<&std::path::Path>,
    cgroup_name: &str,
    child: &mut std::process::Child,
) -> molten::failures::Result<bool> {
    debug_assert!(!cgroup_name.is_empty());
    debug_assert!(child.id() > 0);
    let Some(root) = cgroup_root else {
        return Ok(false);
    };
    match molten_node_host::compute_agent::host_fs::enroll_pid_in_cgroup_v2(root, cgroup_name, child.id()) {
        Ok(_) => Ok(true),
        Err(err) if is_esrch_enrollment_after_fast_exit(&err, child) => Ok(false),
        Err(err) => {
            if let Err(kill_err) = child.kill()
                && kill_err.kind() != std::io::ErrorKind::InvalidInput
            {
                eprintln!("warning: failed to terminate unenrolled compute child: {kill_err}");
            }
            if let Err(wait_err) = child.wait() {
                eprintln!("warning: failed to reap unenrolled compute child: {wait_err}");
            }
            Err(err)
        }
    }
}

pub(super) fn wait_for_child_with_ttl(
    child: &mut std::process::Child,
    remaining_ttl_secs: u64,
    clock: &mut molten::fabric_time::LiveClockAdapter,
) -> molten::failures::Result<(std::process::ExitStatus, bool)> {
    let start_ns = clock.observe_monotonic()?.ticks;
    let deadline_ns = start_ns.saturating_add(remaining_ttl_secs.saturating_mul(1_000_000_000));
    debug_assert!(deadline_ns >= start_ns);
    debug_assert!(child.id() > 0);
    let mut is_timed_out = false;
    let status = loop {
        match child.try_wait().map_err(molten::failures::Failure::from)? {
            Some(status) => break status,
            None => {
                let now_ns = clock.observe_monotonic()?.ticks;
                if now_ns >= deadline_ns {
                    is_timed_out = true;
                    if let Err(kill_err) = child.kill()
                        && kill_err.kind() != std::io::ErrorKind::InvalidInput
                    {
                        eprintln!("warning: failed to terminate timed-out compute child: {kill_err}");
                    }
                    break child.wait().map_err(molten::failures::Failure::from)?;
                }
                let remaining = std::time::Duration::from_nanos(deadline_ns.saturating_sub(now_ns));
                std::thread::sleep(EXEC_POLL_INTERVAL.min(remaining));
            }
        }
    };
    Ok((status, is_timed_out))
}

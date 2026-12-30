//! Lease-scoped command execution for `molten compute exec --lease <id> -- <cmd>`.
//!
//! Enforces fail-closed lease validity, host matching, symlink-safe cgroup v2 leaf validation and
//! PID enrollment via `molten-node-host`, device environment injection, and remaining lease TTL
//! termination while preserving `#![forbid(unsafe_code)]` in `molten-cli`.

use std::io::Read as _;

use molten::compute_capacity::ComputeBackendPort as _;

/// Maximum captured stdout/stderr bytes per stream when `--json` is enabled (64 KiB).
const MAX_EXEC_CAPTURE_BYTES: usize = 65_536;
/// Maximum permitted environment variable count injected into a lease-scoped child.
const MAX_EXEC_ENV_VARS: usize = 64;
/// Maximum byte length for an injected environment variable name or value.
const MAX_EXEC_ENV_BYTES: usize = 512;
/// Poll interval while waiting for child exit against remaining lease TTL.
const EXEC_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(10);

/// Structured receipt emitted by `molten compute exec --json`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ComputeExecReceipt {
    pub schema: String,
    pub allocation_id: String,
    pub host_id: String,
    pub view_id: String,
    pub cgroup_name: String,
    pub cgroup_enrolled: bool,
    pub env_vars: std::collections::BTreeMap<String, String>,
    pub remaining_ttl_secs: u64,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub succeeded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
}

fn validate_env_pair(key: &str, value: &str) -> molten::failures::Result<()> {
    let valid_key = !key.is_empty()
        && key.len() <= MAX_EXEC_ENV_BYTES
        && key.bytes().enumerate().all(|(idx, b)| {
            if idx == 0 {
                b.is_ascii_alphabetic() || b == b'_'
            } else {
                b.is_ascii_alphanumeric() || b == b'_'
            }
        });
    if !valid_key {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid persisted environment variable name '{key}'"
        )));
    }
    if value.len() > MAX_EXEC_ENV_BYTES || value.bytes().any(|b| b == 0 || b.is_ascii_control()) {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid persisted environment variable value for '{key}'"
        )));
    }
    Ok(())
}

fn resolve_exec_env(
    persisted: &std::collections::BTreeMap<String, String>,
    planned: &std::collections::BTreeMap<String, String>,
) -> molten::failures::Result<std::collections::BTreeMap<String, String>> {
    if persisted.len().saturating_add(planned.len()) > MAX_EXEC_ENV_VARS {
        return Err(molten::failures::Failure::invalid_harness("lease environment variables exceed maximum bound"));
    }
    let mut merged = std::collections::BTreeMap::new();
    for (k, v) in persisted {
        validate_env_pair(k, v)?;
        merged.insert(k.clone(), v.clone());
    }
    for (k, v) in planned {
        validate_env_pair(k, v)?;
        merged.insert(k.clone(), v.clone());
    }
    Ok(merged)
}

fn spawn_bounded_reader(pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let limit = u64::try_from(MAX_EXEC_CAPTURE_BYTES).unwrap_or(65_536);
        let _ = pipe.take(limit).read_to_end(&mut buf);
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

pub(super) fn execute_exec(args: &super::input::ComputeExecArgs) -> molten::failures::Result<ComputeExecReceipt> {
    super::input::validate_cli_id(&args.lease, "--lease")?;
    if let Some(host_id) = args.host_id.as_deref() {
        super::input::validate_cli_id(host_id, "--host-id")?;
    }
    let Some((program, cmd_args)) = args.command.split_first() else {
        return Err(molten::failures::Failure::invalid_harness("compute exec requires a command after '--'"));
    };
    if program.is_empty() || program.bytes().any(|b| b == 0) {
        return Err(molten::failures::Failure::invalid_harness("compute exec command must be non-empty"));
    }

    let probed = super::probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let now_epoch = molten_node_host::compute_agent::host_fs::now_epoch_seconds().max(probed.offer.observed_at);
    let existing_live = super::book::load_live_reservations_readonly(&args.state_root, now_epoch)?;

    let target = existing_live.iter().find(|rec| rec.allocation_id == args.lease).ok_or_else(|| {
        molten::failures::Failure::invalid_harness(format!(
            "active compute lease {} not found or expired in {}",
            args.lease,
            args.state_root.display()
        ))
    })?;

    if target.valid_until <= now_epoch {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute lease {} expired (valid_until={} <= now={now_epoch})",
            target.allocation_id, target.valid_until
        )));
    }
    if target.host_id != probed.offer.host_id {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute lease {} belongs to host {}, refusing exec on host {}",
            target.allocation_id, target.host_id, probed.offer.host_id
        )));
    }

    let mut actuator = molten::compute_capacity::LiveComputeActuator::from_probed(&probed, None, now_epoch);
    for prior in &existing_live {
        if prior.host_id != probed.offer.host_id {
            continue;
        }
        let prior_alloc = super::book::persisted_to_allocation(prior, &probed);
        actuator.activate(&prior_alloc).map_err(|issue| {
            molten::failures::Failure::invalid_harness(format!(
                "failed to verify active reservation {} before exec: {}",
                prior.allocation_id, issue.message
            ))
        })?;
    }
    let plan = actuator
        .active_plan(&target.allocation_id)
        .cloned()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("replayed lease missing isolation plan"))?;

    if let Some(persisted_cgroup) = target.cgroup_name.as_deref() {
        if !molten_node_host::compute_agent::host_fs::is_valid_cgroup_leaf(persisted_cgroup) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "persisted cgroup_name {persisted_cgroup} for lease {} is invalid",
                target.allocation_id
            )));
        }
        if persisted_cgroup != plan.cgroup_name {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "persisted cgroup_name {persisted_cgroup} does not match expected leaf {}",
                plan.cgroup_name
            )));
        }
    }

    if let Some(cgroup_root) = args.cgroup_root.as_deref() {
        let _leaf = molten_node_host::compute_agent::host_fs::validate_cgroup_v2_leaf(cgroup_root, &plan.cgroup_name)?;
    }

    let effective_env = resolve_exec_env(&target.env_vars, &plan.env_vars)?;
    let remaining_ttl_secs = target.valid_until.saturating_sub(now_epoch);
    if remaining_ttl_secs == 0 {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute lease {} has zero remaining TTL",
            target.allocation_id
        )));
    }

    let mut cmd = std::process::Command::new(program);
    cmd.args(cmd_args);
    cmd.envs(&effective_env);
    if args.json {
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
    }

    let mut child = cmd.spawn().map_err(molten::failures::Failure::from)?;
    let mut cgroup_enrolled = false;
    if let Some(cgroup_root) = args.cgroup_root.as_deref() {
        match molten_node_host::compute_agent::host_fs::enroll_pid_in_cgroup_v2(
            cgroup_root,
            &plan.cgroup_name,
            child.id(),
        ) {
            Ok(_) => {
                cgroup_enrolled = true;
            }
            Err(err) if is_esrch_enrollment_after_fast_exit(&err, &mut child) => {
                cgroup_enrolled = false;
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
        }
    }

    let stdout_thread = child.stdout.take().map(spawn_bounded_reader);
    let stderr_thread = child.stderr.take().map(spawn_bounded_reader);

    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(remaining_ttl_secs))
        .unwrap_or_else(std::time::Instant::now);

    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(molten::failures::Failure::from)? {
            Some(status) => break status,
            None => {
                if std::time::Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().map_err(molten::failures::Failure::from)?;
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                std::thread::sleep(EXEC_POLL_INTERVAL.min(remaining));
            }
        }
    };

    let captured_stdout = stdout_thread.and_then(|handle| handle.join().ok());
    let captured_stderr = stderr_thread.and_then(|handle| handle.join().ok());
    let exit_code = status.code();
    let succeeded = !timed_out && status.success();

    Ok(ComputeExecReceipt {
        schema: String::from(molten::compute_capacity::RESERVATION_SCHEMA),
        allocation_id: target.allocation_id.clone(),
        host_id: target.host_id.clone(),
        view_id: target.view_id.clone(),
        cgroup_name: plan.cgroup_name,
        cgroup_enrolled,
        env_vars: effective_env,
        remaining_ttl_secs,
        exit_code,
        timed_out,
        succeeded,
        stdout: captured_stdout,
        stderr: captured_stderr,
    })
}

pub(super) fn run_exec(args: &super::input::ComputeExecArgs) -> molten::failures::Result<()> {
    let receipt = execute_exec(args)?;
    if args.json {
        let rendered = serde_json::to_string_pretty(&receipt)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{rendered}");
    }
    if receipt.timed_out {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute exec lease {} exceeded remaining TTL ({}s); child terminated",
            receipt.allocation_id, receipt.remaining_ttl_secs
        )));
    }
    if !receipt.succeeded {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute exec command exited unsuccessfully (exit_code={:?})",
            receipt.exit_code
        )));
    }
    Ok(())
}

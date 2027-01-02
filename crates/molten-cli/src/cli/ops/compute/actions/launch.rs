//! Lease-scoped command execution for `molten compute exec --lease <id> -- <cmd>`.
//!
//! Enforces fail-closed lease validity, host matching, symlink-safe cgroup v2 leaf validation and
//! PID enrollment via `molten-node-host`, device environment injection, and remaining lease TTL
//! termination while preserving `#![forbid(unsafe_code)]` in `molten-cli`.

use molten::compute_capacity::ComputeBackendPort as _;

/// Maximum permitted environment variable count injected into a lease-scoped child.
const MAX_EXEC_ENV_VARS: usize = 64;
/// Maximum byte length for an injected environment variable name or value.
const MAX_EXEC_ENV_BYTES: usize = 512;

/// Structured receipt emitted by `molten compute exec --json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

struct EnvEntry<'a> {
    key: &'a str,
    value: &'a str,
}

fn validate_env_pair(entry: EnvEntry<'_>) -> molten::failures::Result<()> {
    let EnvEntry { key, value } = entry;
    let is_valid_key = !key.is_empty()
        && key.len() <= MAX_EXEC_ENV_BYTES
        && key.bytes().enumerate().all(|(idx, b)| {
            if idx == 0 {
                b.is_ascii_alphabetic() || b == b'_'
            } else {
                b.is_ascii_alphanumeric() || b == b'_'
            }
        });
    if !is_valid_key {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid persisted environment variable name '{key}'"
        )));
    }
    if value.len() > MAX_EXEC_ENV_BYTES || value.bytes().any(|b| b == 0 || b.is_ascii_control()) {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid persisted environment variable value for '{key}'"
        )));
    }
    debug_assert!(!key.is_empty() && key.len() <= MAX_EXEC_ENV_BYTES);
    debug_assert!(value.len() <= MAX_EXEC_ENV_BYTES);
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
        if merged.len() >= MAX_EXEC_ENV_VARS {
            return Err(molten::failures::Failure::invalid_harness("lease environment variables exceed maximum bound"));
        }
        validate_env_pair(EnvEntry { key: k, value: v })?;
        merged.insert(k.clone(), v.clone());
    }
    for (k, v) in planned {
        if merged.len() >= MAX_EXEC_ENV_VARS {
            return Err(molten::failures::Failure::invalid_harness("lease environment variables exceed maximum bound"));
        }
        validate_env_pair(EnvEntry { key: k, value: v })?;
        merged.insert(k.clone(), v.clone());
    }
    debug_assert!(merged.len() <= MAX_EXEC_ENV_VARS);
    debug_assert!(merged.len() >= planned.len());
    Ok(merged)
}

fn validate_exec_args(args: &super::super::input::ComputeExecArgs) -> molten::failures::Result<(&str, &[String])> {
    super::super::input::validate_identifier(&args.lease, super::super::input::FieldName("--lease"))?;
    if let Some(host_id) = args.host_id.as_deref() {
        super::super::input::validate_identifier(host_id, super::super::input::FieldName("--host-id"))?;
    }
    let Some((program, cmd_args)) = args.command.split_first() else {
        return Err(molten::failures::Failure::invalid_harness("compute exec requires a command after '--'"));
    };
    if program.is_empty() || program.bytes().any(|b| b == 0) {
        return Err(molten::failures::Failure::invalid_harness("compute exec command must be non-empty"));
    }
    Ok((program, cmd_args))
}

fn resolve_active_lease_plan(
    args: &super::super::input::ComputeExecArgs,
    probed: &molten::compute_capacity::ProbedHostResources,
    now_epoch: u64,
) -> molten::failures::Result<(
    super::super::book::PersistedReservation,
    molten::compute_capacity::ReservationIsolationPlan,
)> {
    let existing_live = super::super::book::load_live_reservations_readonly(&args.state_root, now_epoch)?;
    let target = existing_live
        .iter()
        .find(|rec| rec.allocation_id == args.lease)
        .ok_or_else(|| {
            molten::failures::Failure::invalid_harness(format!(
                "active compute lease {} not found or expired in {}",
                args.lease,
                args.state_root.display()
            ))
        })?
        .clone();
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
    let mut actuator = molten::compute_capacity::LiveHostActuator::from_probed(probed, None, now_epoch);
    for prior in &existing_live {
        if prior.host_id != probed.offer.host_id {
            continue;
        }
        let prior_alloc = super::super::book::persisted_to_allocation(prior, probed);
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
    debug_assert_eq!(target.host_id, probed.offer.host_id);
    debug_assert!(target.valid_until > now_epoch);
    Ok((target, plan))
}

pub(in super::super) fn execute_exec(
    args: &super::super::input::ComputeExecArgs,
) -> molten::failures::Result<ComputeExecReceipt> {
    let (program, cmd_args) = validate_exec_args(args)?;
    let probed = super::super::probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let now_epoch = molten_node_host::compute_agent::host_fs::now_epoch_seconds().max(probed.offer.observed_at);
    let (target, plan) = resolve_active_lease_plan(args, &probed, now_epoch)?;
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
    let is_cgroup_enrolled =
        super::process::enroll_child_cgroup(args.cgroup_root.as_deref(), &plan.cgroup_name, &mut child)?;
    let stdout_thread = child.stdout.take().map(super::process::spawn_bounded_reader);
    let stderr_thread = child.stderr.take().map(super::process::spawn_bounded_reader);
    let mut clock = molten::world_witness::live_clock()?;
    let (status, is_timed_out) = super::process::wait_for_child_with_ttl(&mut child, remaining_ttl_secs, &mut clock)?;
    let captured_stdout = stdout_thread.and_then(|handle| handle.join().ok());
    let captured_stderr = stderr_thread.and_then(|handle| handle.join().ok());
    let exit_code = status.code();
    let is_succeeded = !is_timed_out && status.success();
    debug_assert!(remaining_ttl_secs > 0);
    debug_assert_eq!(target.host_id, probed.offer.host_id);
    Ok(ComputeExecReceipt {
        schema: String::from(molten::compute_capacity::RESERVATION_SCHEMA),
        allocation_id: target.allocation_id,
        host_id: target.host_id,
        view_id: target.view_id,
        cgroup_name: plan.cgroup_name,
        cgroup_enrolled: is_cgroup_enrolled,
        env_vars: effective_env,
        remaining_ttl_secs,
        exit_code,
        timed_out: is_timed_out,
        succeeded: is_succeeded,
        stdout: captured_stdout,
        stderr: captured_stderr,
    })
}

pub(in super::super) fn run_exec(args: &super::super::input::ComputeExecArgs) -> molten::failures::Result<()> {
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
    debug_assert!(!receipt.timed_out);
    debug_assert!(receipt.succeeded);
    Ok(())
}

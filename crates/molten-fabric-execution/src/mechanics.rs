use super::*;

const STDOUT_ROLE: &str = "stdout-retained-prefix";
const STDERR_ROLE: &str = "stderr-retained-prefix";
pub(super) const PUBLICATION_FAILURE_CODE: &str = "execution-output-publication-failed";

pub(super) fn validate_resolved_context(request: &Request, resolved: &ResolvedContext) -> Result<(), String> {
    let plan = &request.plan.resolution;
    if resolved.executable_artifact_ref != plan.executable_artifact_ref {
        return Err("resolved executable artifact identity differs from the admitted plan".to_string());
    }
    if resolved.executable_identity_ref != plan.executable_identity_ref {
        return Err("resolved executable measurement differs from the admitted plan".to_string());
    }
    if resolved.workspace_ref != plan.workspace_ref {
        return Err("resolved workspace capability differs from the admitted plan".to_string());
    }
    if resolved.stdin_ref != plan.stdin_ref {
        return Err("resolved stdin content differs from the admitted plan".to_string());
    }
    if !resolved.executable_path.is_absolute() {
        return Err("resolved executable path is not absolute".to_string());
    }
    if !resolved.workspace_path.is_absolute() {
        return Err("resolved workspace path is not absolute".to_string());
    }
    match (&resolved.stdin_ref, &resolved.stdin_bytes) {
        (None, None) => {}
        (Some(stdin_ref), Some(bytes)) => {
            if molten_preserves_shell::content_ref_from_bytes(bytes) != *stdin_ref {
                return Err("resolved stdin bytes do not hash to the admitted stdin reference".to_string());
            }
        }
        (None, Some(_)) | (Some(_), None) => {
            return Err("resolved stdin reference and bytes are inconsistent".to_string());
        }
    }
    if resolved
        .stdin_bytes
        .as_ref()
        .is_some_and(|bytes| u64::try_from(bytes.len()).ok() > Some(request.plan.request.limits.stdin_max_bytes))
    {
        return Err("resolved stdin exceeds the admitted byte bound".to_string());
    }
    debug_assert!(resolved.executable_path.is_absolute());
    debug_assert!(resolved.workspace_path.is_absolute());
    Ok(())
}

pub(super) fn bounded_request(
    request: &Request,
    resolved: &ResolvedContext,
    program: std::path::PathBuf,
) -> Result<bounded_exec::RunRequest, String> {
    let limits = request.plan.request.limits;
    let stdin_max_bytes = usize::try_from(limits.stdin_max_bytes)
        .map_err(|_| "stdin byte bound does not fit the host platform".to_string())?;
    let stdout_max_bytes = usize::try_from(limits.stdout_max_bytes)
        .map_err(|_| "stdout byte bound does not fit the host platform".to_string())?;
    let stderr_max_bytes = usize::try_from(limits.stderr_max_bytes)
        .map_err(|_| "stderr byte bound does not fit the host platform".to_string())?;
    let outcome_policy = bounded_exec::OutcomePolicy::new(
        request.plan.request.accepted_exit_codes.clone(),
        request.plan.request.reject_stdout_truncation,
        request.plan.request.reject_stderr_truncation,
    )
    .map_err(|error| format!("execution outcome policy is invalid: {error:?}"))?;
    let input = resolved.stdin_bytes.clone().map_or(bounded_exec::Input::Null, bounded_exec::Input::Bytes);
    debug_assert!(resolved.workspace_path.is_absolute());
    debug_assert!(!program.as_os_str().is_empty());
    Ok(bounded_exec::RunRequest {
        command: bounded_exec::CommandSpec {
            program,
            args: request.plan.request.arguments.iter().map(std::ffi::OsString::from).collect(),
            current_dir: resolved.workspace_path.clone(),
            environment_mode: bounded_exec::EnvironmentMode::Clear,
            environment: request
                .plan
                .request
                .environment
                .iter()
                .map(|entry| (std::ffi::OsString::from(&entry.name), std::ffi::OsString::from(&entry.value)))
                .collect(),
            input,
        },
        limits: bounded_exec::ExecutionLimits {
            timeout_ms: limits.timeout_ms,
            stdin_max_bytes,
            stdout_max_bytes,
            stderr_max_bytes,
            poll_interval_ms: limits.poll_interval_ms,
            teardown_timeout_ms: limits.teardown_timeout_ms,
        },
        termination_scope: match request.plan.request.termination_scope {
            RunnerTerminationScope::DirectChild => bounded_exec::TerminationScope::Child,
            RunnerTerminationScope::ProcessGroup => bounded_exec::TerminationScope::ProcessGroup,
        },
        outcome_policy,
    })
}

pub(super) fn process_observation(output: bounded_exec::ExecutionOutput) -> Result<ProcessObservation, String> {
    let lifecycle = match output.completion {
        bounded_exec::Completion::Exited => RunnerStageState::Exited,
        bounded_exec::Completion::TimedOut => RunnerStageState::TimedOut,
        bounded_exec::Completion::Cancelled => RunnerStageState::Cancelled,
    };
    let disposition = match output.disposition {
        bounded_exec::Disposition::Succeeded => ObservedDisposition::ExitPolicyAccepted,
        bounded_exec::Disposition::ExitFailed => ObservedDisposition::ExitPolicyRejected,
        bounded_exec::Disposition::TimedOut => ObservedDisposition::TimedOut,
        bounded_exec::Disposition::Cancelled => ObservedDisposition::Cancelled,
        bounded_exec::Disposition::OutputLimitExceeded(_) => ObservedDisposition::OutputPolicyRejected,
    };
    let stdout = retained_stream(STDOUT_ROLE, output.stdout)?;
    let stderr = retained_stream(STDERR_ROLE, output.stderr)?;
    debug_assert_eq!(stdout.role, STDOUT_ROLE);
    debug_assert_eq!(stderr.role, STDERR_ROLE);
    Ok(ProcessObservation {
        lifecycle,
        start_observed: true,
        terminal_observed: true,
        teardown_observed: true,
        exit_code: output.exit_code,
        signal: output.signal,
        disposition,
        stdout,
        stderr,
    })
}

fn retained_stream(role: &str, output: bounded_exec::CapturedOutput) -> Result<RetainedStream, String> {
    let observed_bytes = u64::try_from(output.observed_bytes)
        .map_err(|_| "observed execution output byte count does not fit u64".to_string())?;
    let retained_byte_count = u64::try_from(output.bytes.len())
        .map_err(|_| "retained execution output byte count does not fit u64".to_string())?;
    Ok(RetainedStream {
        role: role.to_string(),
        retained_bytes: output.bytes,
        observed_bytes,
        retained_byte_count,
        truncated: output.truncated,
    })
}

pub(super) fn publish_stream<P: ExecutionOutputPublisher>(
    publisher: &mut P,
    operation_ref: &str,
    stream: &RetainedStream,
) -> StreamPublication {
    match publisher.publish(operation_ref, stream) {
        Ok(published) => StreamPublication::Published(published),
        Err(_) => StreamPublication::Failed {
            diagnostic_code: PUBLICATION_FAILURE_CODE,
        },
    }
}

/// Process and receipt evidence attached to an execution port failure, when the run got that far.
pub(super) struct FailureEvidence {
    pub(super) process_observation: Option<ProcessObservation>,
    pub(super) receipt: Option<Receipt>,
}

impl FailureEvidence {
    pub(super) const NONE: Self = Self {
        process_observation: None,
        receipt: None,
    };
}

use super::*;

const EXECUTION_PROFILE_RECORD: &str = "fabric-execution-profile-v1";
const EXECUTION_REQUEST_RECORD: &str = "fabric-execution-request-v1";
const EXECUTION_RECEIPT_RECORD: &str = "fabric-execution-receipt-v1";
const EXECUTION_STREAM_RECORD: &str = "fabric-execution-stream-v1";
const NO_VALUE: &str = "none";

pub(super) fn profile_value(profile: &AdmittedRunnerSpec) -> preserves::IOValue {
    let descriptor = &profile.descriptor;
    debug_assert!(!descriptor.profile_id.is_empty());
    debug_assert!(!descriptor.schema.is_empty());
    molten_preserves_shell::record(EXECUTION_PROFILE_RECORD, vec![
        field("schema", molten_preserves_shell::string(&descriptor.schema)),
        field("profile-id", molten_preserves_shell::string(&descriptor.profile_id)),
        field("profile-contract-ref", molten_preserves_shell::string(&descriptor.profile_ref)),
        field("kind", molten_preserves_shell::string(descriptor.kind.as_str())),
        field("platform", molten_preserves_shell::string(descriptor.platform.as_str())),
        field(
            "termination-scopes",
            molten_preserves_shell::sequence(
                descriptor
                    .supported_termination_scopes
                    .iter()
                    .map(|scope| molten_preserves_shell::string(scope.as_str()))
                    .collect(),
            ),
        ),
        field("max-timeout-ms", molten_preserves_shell::u64_value(descriptor.max_timeout_ms)),
        field("max-stdin-bytes", molten_preserves_shell::u64_value(descriptor.max_stdin_bytes)),
        field("max-stdout-bytes", molten_preserves_shell::u64_value(descriptor.max_stdout_bytes)),
        field("max-stderr-bytes", molten_preserves_shell::u64_value(descriptor.max_stderr_bytes)),
        field("max-poll-interval-ms", molten_preserves_shell::u64_value(descriptor.max_poll_interval_ms)),
        field("max-teardown-timeout-ms", molten_preserves_shell::u64_value(descriptor.max_teardown_timeout_ms)),
        field("component-repository", molten_preserves_shell::string(&descriptor.component_repository)),
        field("component-revision", molten_preserves_shell::string(&descriptor.component_revision)),
        field("component-license", molten_preserves_shell::string(&descriptor.component_license)),
        field("component-package", molten_preserves_shell::string(&descriptor.component_package)),
        field(
            "conformance-refs",
            molten_preserves_shell::sequence(
                descriptor.conformance_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ),
        field(
            "non-claims",
            molten_preserves_shell::sequence(
                descriptor.non_claims.iter().map(|claim| molten_preserves_shell::string(claim.as_str())).collect(),
            ),
        ),
    ])
}

fn environment_entries_value(environment: &[EnvironmentEntry]) -> preserves::IOValue {
    molten_preserves_shell::sequence(
        environment
            .iter()
            .map(|entry| {
                molten_preserves_shell::record("environment-entry-v1", vec![
                    field("name", molten_preserves_shell::string(&entry.name)),
                    field("value", molten_preserves_shell::string(&entry.value)),
                    field("class", molten_preserves_shell::string(entry.value_class.as_str())),
                ])
            })
            .collect(),
    )
}

fn bool_atom_value(value: bool) -> preserves::IOValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

pub(super) fn request_value(plan: &AdmittedRunnerPlan, profile_admission_ref: &str) -> preserves::IOValue {
    let request = &plan.request;
    debug_assert!(!profile_admission_ref.is_empty());
    debug_assert!(!request.operation_ref.is_empty());
    molten_preserves_shell::record(EXECUTION_REQUEST_RECORD, vec![
        field("schema", molten_preserves_shell::string(&request.schema)),
        field("profile-admission-ref", molten_preserves_shell::string(profile_admission_ref)),
        field("profile-contract-ref", molten_preserves_shell::string(&request.profile_ref)),
        field("operation-ref", molten_preserves_shell::string(&request.operation_ref)),
        field("idempotency-ref", molten_preserves_shell::string(&request.idempotency_ref)),
        field("extension-id", molten_preserves_shell::string(&request.extension_id)),
        field("service-id", molten_preserves_shell::string(&request.service_id)),
        field("callback-ref", molten_preserves_shell::string(&request.callback_ref)),
        field("effect-ref", molten_preserves_shell::string(&request.effect_ref)),
        field("generation", molten_preserves_shell::u64_value(request.generation)),
        field("executable-artifact-ref", molten_preserves_shell::string(&request.executable_artifact_ref)),
        field("executable-identity-ref", molten_preserves_shell::string(&request.executable_identity_ref)),
        field(
            "arguments",
            molten_preserves_shell::sequence(request.arguments.iter().map(molten_preserves_shell::string).collect()),
        ),
        field("environment", environment_entries_value(&request.environment)),
        field("environment-mode", molten_preserves_shell::string(request.environment_mode.as_str())),
        field("invocation-mode", molten_preserves_shell::string(request.invocation_mode.as_str())),
        field("executable-resolution", molten_preserves_shell::string(request.executable_resolution.as_str())),
        field("workspace-ref", molten_preserves_shell::string(&request.workspace_ref)),
        field("workspace-mode", molten_preserves_shell::string(request.workspace_mode.as_str())),
        field("stdin-ref", molten_preserves_shell::string(request.stdin_ref.as_deref().unwrap_or(NO_VALUE))),
        field("timeout-ms", molten_preserves_shell::u64_value(request.limits.timeout_ms)),
        field("stdin-max-bytes", molten_preserves_shell::u64_value(request.limits.stdin_max_bytes)),
        field("stdout-max-bytes", molten_preserves_shell::u64_value(request.limits.stdout_max_bytes)),
        field("stderr-max-bytes", molten_preserves_shell::u64_value(request.limits.stderr_max_bytes)),
        field("poll-interval-ms", molten_preserves_shell::u64_value(request.limits.poll_interval_ms)),
        field("teardown-timeout-ms", molten_preserves_shell::u64_value(request.limits.teardown_timeout_ms)),
        field("termination-scope", molten_preserves_shell::string(request.termination_scope.as_str())),
        field(
            "accepted-exit-codes",
            molten_preserves_shell::sequence(
                request
                    .accepted_exit_codes
                    .iter()
                    .map(|code| molten_preserves_shell::string(code.to_string()))
                    .collect(),
            ),
        ),
        field("reject-stdout-truncation", bool_atom_value(request.reject_stdout_truncation)),
        field("reject-stderr-truncation", bool_atom_value(request.reject_stderr_truncation)),
        field("authority-ref", molten_preserves_shell::string(&request.authority_ref)),
        field("resource-grant-ref", molten_preserves_shell::string(&request.resource_grant_ref)),
        field("executable-authority-ref", molten_preserves_shell::string(&plan.authority.executable_authority_ref)),
        field("provenance-ref", molten_preserves_shell::string(&plan.authority.provenance_ref)),
        field("effect-admission-ref", molten_preserves_shell::string(&plan.authority.effect_admission_ref)),
        field("workspace-authority-ref", molten_preserves_shell::string(&plan.authority.workspace_authority_ref)),
        field("process-authority-ref", molten_preserves_shell::string(&plan.authority.process_authority_ref)),
        field("policy-ref", molten_preserves_shell::string(&plan.authority.policy_ref)),
    ])
}

pub(super) fn receipt_value(
    request: &Request,
    profile: &Profile,
    process: &ProcessObservation,
    stdout_publication: &StreamPublication,
    stderr_publication: &StreamPublication,
) -> preserves::IOValue {
    molten_preserves_shell::record(EXECUTION_RECEIPT_RECORD, vec![
        field("schema", molten_preserves_shell::string(EXECUTION_RECEIPT_SCHEMA)),
        field("request-ref", molten_preserves_shell::string(&request.request_ref)),
        field("profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("operation-ref", molten_preserves_shell::string(&request.plan.request.operation_ref)),
        field("generation", molten_preserves_shell::u64_value(request.plan.request.generation)),
        field("lifecycle", molten_preserves_shell::string(process.lifecycle.as_str())),
        field(
            "start-observed",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(process.start_observed)),
        ),
        field(
            "terminal-observed",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(process.terminal_observed)),
        ),
        field(
            "teardown-observed",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(process.teardown_observed)),
        ),
        field(
            "exit-code",
            molten_preserves_shell::string(
                process.exit_code.map_or_else(|| NO_VALUE.to_string(), |code| code.to_string()),
            ),
        ),
        field(
            "signal",
            molten_preserves_shell::string(
                process.signal.map_or_else(|| NO_VALUE.to_string(), |signal| signal.to_string()),
            ),
        ),
        field("disposition", molten_preserves_shell::string(process.disposition.as_str())),
        field("stdout", stream_value(&process.stdout, stdout_publication)),
        field("stderr", stream_value(&process.stderr, stderr_publication)),
        field(
            "non-claims",
            molten_preserves_shell::sequence(
                REQUIRED_EXECUTION_NON_CLAIMS
                    .iter()
                    .map(|claim| molten_preserves_shell::string(claim.as_str()))
                    .collect(),
            ),
        ),
    ])
}

fn stream_value(stream: &RetainedStream, publication: &StreamPublication) -> preserves::IOValue {
    let (publication_state, content_ref, publication_receipt_ref, diagnostic_code) = match publication {
        StreamPublication::Published(published) => {
            ("published", published.content_ref.as_str(), published.publication_receipt_ref.as_str(), NO_VALUE)
        }
        StreamPublication::Failed { diagnostic_code } => ("failed", NO_VALUE, NO_VALUE, *diagnostic_code),
    };
    debug_assert!(!stream.role.is_empty());
    debug_assert!(!publication_state.is_empty());
    molten_preserves_shell::record(EXECUTION_STREAM_RECORD, vec![
        field("role", molten_preserves_shell::string(&stream.role)),
        field("observed-bytes", molten_preserves_shell::u64_value(stream.observed_bytes)),
        field("retained-bytes", molten_preserves_shell::u64_value(stream.retained_byte_count)),
        field(
            "truncated",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(stream.truncated)),
        ),
        field("publication", molten_preserves_shell::string(publication_state)),
        field("content-ref", molten_preserves_shell::string(content_ref)),
        field("publication-receipt-ref", molten_preserves_shell::string(publication_receipt_ref)),
        field("diagnostic-code", molten_preserves_shell::string(diagnostic_code)),
    ])
}

pub(super) fn field(name: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record("field", vec![molten_preserves_shell::string(name), value])
}

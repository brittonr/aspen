use super::*;

const EXECUTION_PROFILE_RECORD: &str = "fabric-execution-profile-v1";
const EXECUTION_REQUEST_RECORD: &str = "fabric-execution-request-v1";
const EXECUTION_RECEIPT_RECORD: &str = "fabric-execution-receipt-v1";
const EXECUTION_STREAM_RECORD: &str = "fabric-execution-stream-v1";
const NO_VALUE: &str = "none";

pub(super) fn profile_value(profile: &AdmittedExecutionProfile) -> preserves::IOValue {
    let descriptor = &profile.descriptor;
    crate::codec::record(EXECUTION_PROFILE_RECORD, vec![
        field("schema", crate::codec::string(&descriptor.schema)),
        field("profile-id", crate::codec::string(&descriptor.profile_id)),
        field("profile-contract-ref", crate::codec::string(&descriptor.profile_ref)),
        field("kind", crate::codec::string(descriptor.kind.as_str())),
        field("platform", crate::codec::string(descriptor.platform.as_str())),
        field(
            "termination-scopes",
            crate::codec::sequence(
                descriptor
                    .supported_termination_scopes
                    .iter()
                    .map(|scope| crate::codec::string(scope.as_str()))
                    .collect(),
            ),
        ),
        field("max-timeout-ms", crate::codec::u64_value(descriptor.max_timeout_ms)),
        field("max-stdin-bytes", crate::codec::u64_value(descriptor.max_stdin_bytes)),
        field("max-stdout-bytes", crate::codec::u64_value(descriptor.max_stdout_bytes)),
        field("max-stderr-bytes", crate::codec::u64_value(descriptor.max_stderr_bytes)),
        field("max-poll-interval-ms", crate::codec::u64_value(descriptor.max_poll_interval_ms)),
        field("max-teardown-timeout-ms", crate::codec::u64_value(descriptor.max_teardown_timeout_ms)),
        field("component-repository", crate::codec::string(&descriptor.component_repository)),
        field("component-revision", crate::codec::string(&descriptor.component_revision)),
        field("component-license", crate::codec::string(&descriptor.component_license)),
        field("component-package", crate::codec::string(&descriptor.component_package)),
        field(
            "conformance-refs",
            crate::codec::sequence(descriptor.conformance_refs.iter().map(crate::codec::string).collect()),
        ),
        field(
            "non-claims",
            crate::codec::sequence(
                descriptor.non_claims.iter().map(|claim| crate::codec::string(claim.as_str())).collect(),
            ),
        ),
    ])
}

pub(super) fn request_value(plan: &AdmittedExecutionPlan, profile_admission_ref: &str) -> preserves::IOValue {
    let request = &plan.request;
    crate::codec::record(EXECUTION_REQUEST_RECORD, vec![
        field("schema", crate::codec::string(&request.schema)),
        field("profile-admission-ref", crate::codec::string(profile_admission_ref)),
        field("profile-contract-ref", crate::codec::string(&request.profile_ref)),
        field("operation-ref", crate::codec::string(&request.operation_ref)),
        field("idempotency-ref", crate::codec::string(&request.idempotency_ref)),
        field("extension-id", crate::codec::string(&request.extension_id)),
        field("service-id", crate::codec::string(&request.service_id)),
        field("callback-ref", crate::codec::string(&request.callback_ref)),
        field("effect-ref", crate::codec::string(&request.effect_ref)),
        field("generation", crate::codec::u64_value(request.generation)),
        field("executable-artifact-ref", crate::codec::string(&request.executable_artifact_ref)),
        field("executable-identity-ref", crate::codec::string(&request.executable_identity_ref)),
        field("arguments", crate::codec::sequence(request.arguments.iter().map(crate::codec::string).collect())),
        field(
            "environment",
            crate::codec::sequence(
                request
                    .environment
                    .iter()
                    .map(|entry| {
                        crate::codec::record("environment-entry-v1", vec![
                            field("name", crate::codec::string(&entry.name)),
                            field("value", crate::codec::string(&entry.value)),
                            field("class", crate::codec::string(entry.value_class.as_str())),
                        ])
                    })
                    .collect(),
            ),
        ),
        field("environment-mode", crate::codec::string(request.environment_mode.as_str())),
        field("invocation-mode", crate::codec::string(request.invocation_mode.as_str())),
        field("executable-resolution", crate::codec::string(request.executable_resolution.as_str())),
        field("workspace-ref", crate::codec::string(&request.workspace_ref)),
        field("workspace-mode", crate::codec::string(request.workspace_mode.as_str())),
        field("stdin-ref", crate::codec::string(request.stdin_ref.as_deref().unwrap_or(NO_VALUE))),
        field("timeout-ms", crate::codec::u64_value(request.limits.timeout_ms)),
        field("stdin-max-bytes", crate::codec::u64_value(request.limits.stdin_max_bytes)),
        field("stdout-max-bytes", crate::codec::u64_value(request.limits.stdout_max_bytes)),
        field("stderr-max-bytes", crate::codec::u64_value(request.limits.stderr_max_bytes)),
        field("poll-interval-ms", crate::codec::u64_value(request.limits.poll_interval_ms)),
        field("teardown-timeout-ms", crate::codec::u64_value(request.limits.teardown_timeout_ms)),
        field("termination-scope", crate::codec::string(request.termination_scope.as_str())),
        field(
            "accepted-exit-codes",
            crate::codec::sequence(
                request.accepted_exit_codes.iter().map(|code| crate::codec::string(code.to_string())).collect(),
            ),
        ),
        field("reject-stdout-truncation", crate::codec::bool_value(request.reject_stdout_truncation)),
        field("reject-stderr-truncation", crate::codec::bool_value(request.reject_stderr_truncation)),
        field("authority-ref", crate::codec::string(&request.authority_ref)),
        field("resource-grant-ref", crate::codec::string(&request.resource_grant_ref)),
        field("executable-authority-ref", crate::codec::string(&plan.authority.executable_authority_ref)),
        field("provenance-ref", crate::codec::string(&plan.authority.provenance_ref)),
        field("effect-admission-ref", crate::codec::string(&plan.authority.effect_admission_ref)),
        field("workspace-authority-ref", crate::codec::string(&plan.authority.workspace_authority_ref)),
        field("process-authority-ref", crate::codec::string(&plan.authority.process_authority_ref)),
        field("policy-ref", crate::codec::string(&plan.authority.policy_ref)),
    ])
}

pub(super) fn receipt_value(
    request: &Request,
    profile: &Profile,
    process: &ProcessObservation,
    stdout_publication: &StreamPublication,
    stderr_publication: &StreamPublication,
) -> preserves::IOValue {
    crate::codec::record(EXECUTION_RECEIPT_RECORD, vec![
        field("schema", crate::codec::string(EXECUTION_RECEIPT_SCHEMA)),
        field("request-ref", crate::codec::string(&request.request_ref)),
        field("profile-ref", crate::codec::string(&profile.profile_ref)),
        field("operation-ref", crate::codec::string(&request.plan.request.operation_ref)),
        field("generation", crate::codec::u64_value(request.plan.request.generation)),
        field("lifecycle", crate::codec::string(process.lifecycle.as_str())),
        field("start-observed", crate::codec::bool_value(process.start_observed)),
        field("terminal-observed", crate::codec::bool_value(process.terminal_observed)),
        field("teardown-observed", crate::codec::bool_value(process.teardown_observed)),
        field(
            "exit-code",
            crate::codec::string(process.exit_code.map_or_else(|| NO_VALUE.to_string(), |code| code.to_string())),
        ),
        field(
            "signal",
            crate::codec::string(process.signal.map_or_else(|| NO_VALUE.to_string(), |signal| signal.to_string())),
        ),
        field("disposition", crate::codec::string(process.disposition.as_str())),
        field("stdout", stream_value(&process.stdout, stdout_publication)),
        field("stderr", stream_value(&process.stderr, stderr_publication)),
        field(
            "non-claims",
            crate::codec::sequence(
                REQUIRED_EXECUTION_NON_CLAIMS.iter().map(|claim| crate::codec::string(claim.as_str())).collect(),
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
    crate::codec::record(EXECUTION_STREAM_RECORD, vec![
        field("role", crate::codec::string(&stream.role)),
        field("observed-bytes", crate::codec::u64_value(stream.observed_bytes)),
        field("retained-bytes", crate::codec::u64_value(stream.retained_byte_count)),
        field("truncated", crate::codec::bool_value(stream.truncated)),
        field("publication", crate::codec::string(publication_state)),
        field("content-ref", crate::codec::string(content_ref)),
        field("publication-receipt-ref", crate::codec::string(publication_receipt_ref)),
        field("diagnostic-code", crate::codec::string(diagnostic_code)),
    ])
}

pub(super) fn field(name: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    crate::codec::record("field", vec![crate::codec::string(name), value])
}

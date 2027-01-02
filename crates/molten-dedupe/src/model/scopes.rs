use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteTopicScope<'a> {
    pub topic: &'a str,
    pub consumer_peer: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolSessionScope<'a> {
    pub protocol_ref: &'a str,
    pub session_id: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobWorkerScope<'a> {
    pub job_ref: &'a str,
    pub target_peer: &'a str,
}

/// The delivery scope profile record, derived by `molten_coordination_core::dedup`.
pub fn scope_profile_value(scope: ScopeRefInput<'_>, retention_refs: &[String]) -> Result<IoValue> {
    let value =
        molten_coordination_core::dedup::scope_profile_value(scope, retention_refs).map_err(Failure::from_kernel)?;
    molten_preserves_shell::iovalue_from_packed(&value)
}

pub fn scope_ref(scope: ScopeRefInput<'_>) -> Result<String> {
    molten_coordination_core::dedup::scope_ref(scope).map_err(Failure::from_kernel)
}

pub fn remote_topic_scope_ref(input: RemoteTopicScope<'_>) -> Result<String> {
    let scope_name = format!("{}:{}", input.consumer_peer, input.topic);
    scope_ref(ScopeRefInput {
        profile: SCOPE_REMOTE_TOPIC,
        scope_name: &scope_name,
    })
}

pub fn protocol_session_scope_ref(input: ProtocolSessionScope<'_>) -> Result<String> {
    let scope_name = format!("{}:{}", input.protocol_ref, input.session_id);
    scope_ref(ScopeRefInput {
        profile: SCOPE_PROTOCOL_SESSION,
        scope_name: &scope_name,
    })
}

pub fn job_worker_scope_ref(input: JobWorkerScope<'_>) -> Result<String> {
    let scope_name = format!("{}:{}", input.target_peer, input.job_ref);
    scope_ref(ScopeRefInput {
        profile: SCOPE_JOB_WORKER,
        scope_name: &scope_name,
    })
}

pub fn service_lifecycle_scope_ref(service_id: &str) -> Result<String> {
    scope_ref(ScopeRefInput {
        profile: SCOPE_SERVICE_LIFECYCLE,
        scope_name: service_id,
    })
}

pub fn control_command_scope_ref(input: ControlCommandScopeInput<'_>) -> Result<String> {
    molten_coordination_core::dedup::control_command_scope_ref(input).map_err(Failure::from_kernel)
}

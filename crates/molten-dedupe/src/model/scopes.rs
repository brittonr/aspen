use super::*;

/// The delivery scope profile record, derived by `molten_coordination_core::dedup`.
pub fn scope_profile_value(profile: &str, scope_name: &str, retention_refs: &[String]) -> Result<IoValue> {
    let value = molten_coordination_core::dedup::scope_profile_value(profile, scope_name, retention_refs)
        .map_err(Failure::from_kernel)?;
    molten_preserves_shell::iovalue_from_packed(&value)
}

pub fn scope_ref(profile: &str, scope_name: &str) -> Result<String> {
    molten_coordination_core::dedup::scope_ref(profile, scope_name).map_err(Failure::from_kernel)
}

pub fn remote_topic_scope_ref(topic: &str, consumer_peer: &str) -> Result<String> {
    scope_ref(SCOPE_REMOTE_TOPIC, &format!("{consumer_peer}:{topic}"))
}

pub fn protocol_session_scope_ref(protocol_ref: &str, session_id: &str) -> Result<String> {
    scope_ref(SCOPE_PROTOCOL_SESSION, &format!("{protocol_ref}:{session_id}"))
}

pub fn job_worker_scope_ref(job_ref: &str, target_peer: &str) -> Result<String> {
    scope_ref(SCOPE_JOB_WORKER, &format!("{target_peer}:{job_ref}"))
}

pub fn service_lifecycle_scope_ref(service_id: &str) -> Result<String> {
    scope_ref(SCOPE_SERVICE_LIFECYCLE, service_id)
}

pub fn control_command_scope_ref(group_ref: &str, client_session: &str) -> Result<String> {
    molten_coordination_core::dedup::control_command_scope_ref(group_ref, client_session).map_err(Failure::from_kernel)
}

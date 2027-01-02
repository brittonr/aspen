use super::*;

pub(crate) fn operator_status(status: OperatorStatus) -> crate::failures::Result<OperatorStatusRecord> {
    if status.port_binding_refs.len() > super::catalog::MAX_CANONICAL_EXTENSION_ITEMS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "system-extension status port binding count {} exceeds {}",
            status.port_binding_refs.len(),
            super::catalog::MAX_CANONICAL_EXTENSION_ITEMS
        )));
    }
    let value = crate::codec::record("system-extension-status-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_STATUS_SCHEMA),
        field("extension-id", crate::codec::string(&status.extension_id)),
        field("service-id", crate::codec::string(&status.service_id)),
        field("manifest-ref", crate::codec::string(&status.manifest_ref)),
        field("generation", crate::codec::u64_value(status.generation)),
        field("phase", crate::codec::string(status.phase.as_str())),
        field("execution-profile", crate::codec::string(status.execution_profile.as_str())),
        field("port-binding-refs", strings_value(status.port_binding_refs.iter().map(String::as_str))),
        field("resource-envelope", resource_envelope_value(&status.resources)),
        field("resource-usage", resource_usage_value(status.usage)),
        field("health", crate::codec::string(status.health.as_str())),
        field("restart-attempts", crate::codec::u64_value(status.restart_attempts)),
        field("checkpoint-ref", optional_string(status.checkpoint_ref.as_deref())),
        field("last-lifecycle-ref", optional_string(status.last_lifecycle_ref.as_deref())),
        field("invocation-count", crate::codec::u64_value(status.invocation_count)),
        checks_value(&[
            "bounded-operator-readback",
            "active-generation-visible",
            "profile-and-ports-visible",
            "secret-material-excluded",
            "status-is-not-behavioral-proof",
        ]),
    ]);
    let status_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(status.port_binding_refs.len() <= super::catalog::MAX_CANONICAL_EXTENSION_ITEMS);
    debug_assert!(!status_ref.is_empty());
    Ok(OperatorStatusRecord {
        status_ref,
        status,
        value,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorStatusReadback {
    pub extension_id: String,
    pub service_id: String,
    pub manifest_ref: String,
    pub generation: u64,
    pub phase: String,
    pub execution_profile: String,
    pub health: String,
    pub restart_attempts: u64,
    pub checkpoint_ref: Option<String>,
    pub invocation_count: u64,
    pub status_ref: String,
}

const READBACK_PHASES: [&str; 19] = [
    "absent",
    "installed",
    "admitted",
    "initializing",
    "initialized",
    "starting",
    "running",
    "checkpointing",
    "recovering",
    "draining",
    "drained",
    "failed",
    "restarting",
    "upgrading",
    "rolling-back",
    "shutting-down",
    "quarantined",
    "stopped",
    "removed",
];

const READBACK_EXECUTION_PROFILES: [&str; 3] = ["in-process-native", "native-process", "sandboxed-component"];

const READBACK_HEALTH_STATES: [&str; 7] = [
    "unknown",
    "starting",
    "healthy",
    "degraded",
    "failed",
    "quarantined",
    "stopped",
];

// r[impl molten.system_extension.operator_readback]
pub fn parse_operator_status_readback(value: &preserves::IOValue) -> crate::failures::Result<OperatorStatusReadback> {
    const STATUS_FIELD_COUNT: usize = 16;
    let fields = value
        .collect_simple_record("system-extension-status-v1", Some(STATUS_FIELD_COUNT))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected canonical system-extension status"))?;
    let schema = required_string(&fields[0], "status schema")?;
    if schema != super::SYSTEM_EXTENSION_STATUS_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "system-extension status schema mismatch: {schema}"
        )));
    }
    let extension_id = record_string_field(&fields[1], "extension-id")?;
    let service_id = record_string_field(&fields[2], "service-id")?;
    let manifest_ref = record_string_field(&fields[3], "manifest-ref")?;
    let phase = record_string_field(&fields[5], "phase")?;
    let execution_profile = record_string_field(&fields[6], "execution-profile")?;
    let health = record_string_field(&fields[10], "health")?;
    let checkpoint_ref = record_optional_string_field(&fields[12], "checkpoint-ref")?;
    validate_readback_identifier(&extension_id, crate::codec::FieldLabel("extension-id"))?;
    validate_readback_identifier(&service_id, crate::codec::FieldLabel("service-id"))?;
    crate::codec::validate_content_ref(&manifest_ref)?;
    if let Some(checkpoint_ref) = &checkpoint_ref {
        crate::codec::validate_content_ref(checkpoint_ref)?;
    }
    validate_readback_enum(&phase, crate::codec::FieldLabel("phase"), &READBACK_PHASES)?;
    validate_readback_enum(
        &execution_profile,
        crate::codec::FieldLabel("execution-profile"),
        &READBACK_EXECUTION_PROFILES,
    )?;
    validate_readback_enum(&health, crate::codec::FieldLabel("health"), &READBACK_HEALTH_STATES)?;
    debug_assert_eq!(schema, super::SYSTEM_EXTENSION_STATUS_SCHEMA);
    debug_assert!(value.is_record());
    Ok(OperatorStatusReadback {
        extension_id,
        service_id,
        manifest_ref,
        generation: record_u64_field(&fields[4], "generation")?,
        phase,
        execution_profile,
        health,
        restart_attempts: record_u64_field(&fields[11], "restart-attempts")?,
        checkpoint_ref,
        invocation_count: record_u64_field(&fields[14], "invocation-count")?,
        status_ref: crate::codec::canonical_hash(value)?,
    })
}

fn validate_readback_identifier(value: &str, label: crate::codec::FieldLabel<'_>) -> crate::failures::Result<()> {
    if value.len() > super::catalog::MAX_READBACK_IDENTIFIER_BYTES {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "system-extension {} exceeds {} bytes",
            label.0,
            super::catalog::MAX_READBACK_IDENTIFIER_BYTES
        )));
    }
    crate::codec::validate_stable_id(value, label)
}

fn validate_readback_enum(
    value: &str,
    label: crate::codec::FieldLabel<'_>,
    allowed: &[&str],
) -> crate::failures::Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported system-extension {}: {value}",
            label.0
        )))
    }
}

fn record_string_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<String> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} STRING>")))?;
    required_string(&fields[0], label)
}

fn record_u64_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<u64> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} U64>")))?;
    fields[0]
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("u64 out of range for {label}: {error}")))
}

fn record_optional_string_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<Option<String>> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} OPTION>")))?;
    if fields[0].collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some = fields[0]
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected optional string for {label}")))?;
    required_string(&some[0], label).map(Some)
}

fn required_string(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected string for {label}")))
}

pub(super) fn effect_value(effect: &super::TypedEffectRequest) -> preserves::IOValue {
    let target = match &effect.target {
        super::EffectTarget::FabricPort(key) => port_key_value(key),
        super::EffectTarget::Ambient(ambient) => {
            crate::codec::record("ambient-effect", vec![crate::codec::string(ambient.as_str())])
        }
    };
    crate::codec::record("system-extension-typed-effect-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_TYPED_EFFECT_SCHEMA),
        field("target", target),
        field("operation", crate::codec::string(&effect.operation)),
        field("input-schema-ref", crate::codec::string(&effect.input_schema_ref)),
        field("output-schema-ref", crate::codec::string(&effect.output_schema_ref)),
        field("request-ref", crate::codec::string(&effect.request_ref)),
        field("generation", crate::codec::u64_value(effect.generation.get())),
        field("accounted-bytes", crate::codec::u64_value(effect.accounted_bytes)),
    ])
}

pub(super) fn port_key_value(key: &crate::fabric::FabricPortKey) -> preserves::IOValue {
    crate::codec::record("fabric-port-key", vec![
        crate::codec::string(&key.port_id),
        crate::codec::string(&key.version),
    ])
}

pub(super) fn resource_envelope_value(resources: &super::ResourceEnvelope) -> preserves::IOValue {
    crate::codec::record("resource-envelope-v1", vec![
        field("max-concurrent-callbacks", crate::codec::u64_value(resources.max_concurrent_callbacks)),
        field("max-queued-events", crate::codec::u64_value(resources.max_queued_events)),
        field("max-inflight-bytes", crate::codec::u64_value(resources.max_inflight_bytes)),
        field("max-open-streams", crate::codec::u64_value(resources.max_open_streams)),
        field("max-timers", crate::codec::u64_value(resources.max_timers)),
        field("max-effect-requests", crate::codec::u64_value(resources.max_effect_requests)),
        field("callback-deadline-ticks", crate::codec::u64_value(resources.callback_deadline_ticks)),
        field("shutdown-grace-ticks", crate::codec::u64_value(resources.shutdown_grace_ticks)),
        field("max-restart-attempts", crate::codec::u64_value(resources.max_restart_attempts)),
        field("overload-policy", crate::codec::string(resources.overload_policy.as_str())),
    ])
}

pub(super) fn resource_usage_value(usage: super::ResourceUsage) -> preserves::IOValue {
    crate::codec::record("resource-usage-v1", vec![
        field("concurrent-callbacks", crate::codec::u64_value(usage.concurrent_callbacks)),
        field("queued-events", crate::codec::u64_value(usage.queued_events)),
        field("inflight-bytes", crate::codec::u64_value(usage.inflight_bytes)),
        field("open-streams", crate::codec::u64_value(usage.open_streams)),
        field("timers", crate::codec::u64_value(usage.timers)),
        field("effect-requests", crate::codec::u64_value(usage.effect_requests)),
    ])
}

pub(super) fn optional_failure(failure: Option<super::FailureClass>) -> preserves::IOValue {
    optional_string(failure.map(|failure| failure.as_str()))
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::string(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn optional_native_callback_value(value: Option<&super::GuestCallbackValue>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| {
            crate::codec::record("some", vec![crate::codec::record("native-callback-value-v2", vec![
                crate::codec::string(&value.value_ref),
                crate::codec::sequence(
                    value.bytes.iter().map(|byte| crate::codec::u64_value(u64::from(*byte))).collect(),
                ),
            ])])
        },
    )
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    crate::codec::record(label, vec![value])
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.into_iter().map(crate::codec::string).collect())
}

pub(super) fn checks_value(checks: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(checks.iter().copied()))
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("{label} validation denied: {issues:?}"))
}

use super::*;

pub(crate) fn callback_receipt(
    input: super::manifest::CallbackReceiptInput<'_>,
) -> crate::failures::Result<CallbackReceipt> {
    let approved_effects = if input.decision == CallbackExecutionDecision::Succeeded {
        input.outcome.map_or_else(Vec::new, |outcome| outcome.effects.clone())
    } else {
        Vec::new()
    };
    let effect_values = approved_effects.iter().map(super::readback::effect_value).collect::<Vec<_>>();
    let mut effect_refs = Vec::with_capacity(effect_values.len());
    for value in &effect_values {
        effect_refs.push(crate::codec::canonical_hash(value)?);
    }
    let output_refs = input.outcome.map_or(&[][..], |outcome| outcome.output_refs.as_slice());
    let execution_binding_value = crate::codec::record("system-extension-execution-binding-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_EXECUTION_BINDING_SCHEMA),
        super::readback::field("manifest-ref", crate::codec::string(input.manifest_ref)),
        super::readback::field("execution-profile", crate::codec::string(input.execution_profile.as_str())),
        super::readback::field("callback", crate::codec::string(input.invocation.callback.as_str())),
        super::readback::field("generation", crate::codec::u64_value(input.invocation.generation.get())),
        super::readback::field("sequence", crate::codec::u64_value(input.invocation.sequence)),
        super::readback::field("event-ref", crate::codec::string(&input.invocation.event_ref)),
        super::readback::field("decision", crate::codec::string(input.decision.as_str())),
        super::readback::field("output-refs", super::readback::strings_value(output_refs.iter().map(String::as_str))),
        super::readback::field("effect-refs", super::readback::strings_value(effect_refs.iter().map(String::as_str))),
        super::readback::checks_value(&[
            "executor-invoked",
            "profile-matched",
            "generation-matched",
            "outcome-validated-before-effect-release",
        ]),
    ]);
    let execution_binding_ref = crate::codec::canonical_hash(&execution_binding_value)?;
    let value = crate::codec::record("system-extension-callback-receipt-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_CALLBACK_SCHEMA),
        super::readback::field("manifest-ref", crate::codec::string(input.manifest_ref)),
        super::readback::field("extension-id", crate::codec::string(input.extension_id)),
        super::readback::field("service-id", crate::codec::string(input.service_id)),
        super::readback::field("callback", crate::codec::string(input.invocation.callback.as_str())),
        super::readback::field("generation", crate::codec::u64_value(input.invocation.generation.get())),
        super::readback::field("sequence", crate::codec::u64_value(input.invocation.sequence)),
        super::readback::field("event-ref", crate::codec::string(&input.invocation.event_ref)),
        super::readback::field("execution-binding-ref", crate::codec::string(&execution_binding_ref)),
        super::readback::field("decision", crate::codec::string(input.decision.as_str())),
        super::readback::field("output-refs", super::readback::strings_value(output_refs.iter().map(String::as_str))),
        super::readback::field("effect-refs", super::readback::strings_value(effect_refs.iter().map(String::as_str))),
        super::readback::field(
            "state-ref",
            super::readback::optional_string(input.outcome.and_then(|outcome| outcome.state_ref.as_deref())),
        ),
        super::readback::field(
            "checkpoint-ref",
            super::readback::optional_string(input.outcome.and_then(|outcome| outcome.checkpoint_ref.as_deref())),
        ),
        super::readback::field("diagnostic", super::readback::optional_string(input.diagnostic)),
        super::readback::checks_value(&[
            "real-callback-execution-bound",
            "typed-effects-only",
            "per-event-evidence-profile",
            "success-is-not-semantic-correctness-proof",
        ]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    Ok(CallbackReceipt {
        receipt_ref,
        execution_binding_ref,
        invocation: input.invocation.clone(),
        decision: input.decision,
        approved_effects,
        value,
    })
}

// r[impl molten.system_extension.native_host.effect_completion_value]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortEffectOutput {
    pub output_schema_ref: String,
    pub output_ref: String,
    pub materialized_output: Option<super::NativeCallbackValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectCompletion {
    pub completion_ref: String,
    pub callback_receipt_ref: String,
    pub binding_ref: String,
    pub request_ref: String,
    pub generation: u64,
    pub output_ref: String,
    pub materialized_output: Option<super::NativeCallbackValue>,
    pub value: preserves::IOValue,
}

pub(crate) fn effect_completion(
    callback_receipt_ref: &str,
    binding: &crate::fabric::CanonicalPortBinding,
    effect: &super::TypedEffectRequest,
    output: &PortEffectOutput,
) -> crate::failures::Result<EffectCompletion> {
    crate::codec::validate_content_ref(&output.output_ref)?;
    if output.output_schema_ref != effect.output_schema_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "system-extension effect completion schema mismatch: actual={} expected={}",
            output.output_schema_ref, effect.output_schema_ref
        )));
    }
    if let Some(materialized) = &output.materialized_output {
        crate::codec::validate_content_ref(&materialized.value_ref)?;
        let observed_ref = crate::codec::content_ref_from_bytes(&materialized.bytes);
        if materialized.value_ref != output.output_ref || observed_ref != materialized.value_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "system-extension materialized effect output identity mismatch",
            ));
        }
    }
    let value = crate::codec::record("system-extension-effect-completion-v2", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_EFFECT_COMPLETION_SCHEMA),
        super::readback::field("callback-receipt-ref", crate::codec::string(callback_receipt_ref)),
        super::readback::field("binding-ref", crate::codec::string(&binding.binding_ref)),
        super::readback::field("port-id", crate::codec::string(&binding.binding.key.port_id)),
        super::readback::field("port-version", crate::codec::string(&binding.binding.key.version)),
        super::readback::field("request-ref", crate::codec::string(&effect.request_ref)),
        super::readback::field("generation", crate::codec::u64_value(effect.generation.get())),
        super::readback::field("output-schema-ref", crate::codec::string(&output.output_schema_ref)),
        super::readback::field("output-ref", crate::codec::string(&output.output_ref)),
        super::readback::field(
            "output-value",
            super::readback::optional_native_callback_value(output.materialized_output.as_ref()),
        ),
        super::readback::checks_value(&[
            "exact-bound-port-routed",
            "generation-correlated",
            "output-schema-matched",
            "materialized-output-identity-checked",
            "completion-is-not-durability-proof",
        ]),
    ]);
    let completion_ref = crate::codec::canonical_hash(&value)?;
    Ok(EffectCompletion {
        completion_ref,
        callback_receipt_ref: callback_receipt_ref.to_string(),
        binding_ref: binding.binding_ref.clone(),
        request_ref: effect.request_ref.clone(),
        generation: effect.generation.get(),
        output_ref: output.output_ref.clone(),
        materialized_output: output.materialized_output.clone(),
        value,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationOperation {
    Upgrade,
    Rollback,
}

impl MigrationOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Upgrade => "upgrade",
            Self::Rollback => "rollback",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateMigrationReceipt {
    pub receipt_ref: String,
    pub operation: MigrationOperation,
    pub source_schema: String,
    pub target_schema: String,
    pub value: preserves::IOValue,
}

pub(crate) struct StateMigrationReceiptInput<'a> {
    pub operation: MigrationOperation,
    pub extension_id: &'a str,
    pub service_id: &'a str,
    pub previous_manifest_ref: &'a str,
    pub next_manifest_ref: &'a str,
    pub source_schema: &'a str,
    pub target_schema: &'a str,
    pub checkpoint_ref: &'a str,
    pub generation: u64,
}

pub(crate) fn canonical_state_migration_receipt(
    input: StateMigrationReceiptInput<'_>,
) -> crate::failures::Result<StateMigrationReceipt> {
    let value = crate::codec::record("system-extension-state-migration-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_STATE_MIGRATION_SCHEMA),
        super::readback::field("operation", crate::codec::string(input.operation.as_str())),
        super::readback::field("extension-id", crate::codec::string(input.extension_id)),
        super::readback::field("service-id", crate::codec::string(input.service_id)),
        super::readback::field("previous-manifest-ref", crate::codec::string(input.previous_manifest_ref)),
        super::readback::field("next-manifest-ref", crate::codec::string(input.next_manifest_ref)),
        super::readback::field("source-schema", crate::codec::string(input.source_schema)),
        super::readback::field("target-schema", crate::codec::string(input.target_schema)),
        super::readback::field("checkpoint-ref", crate::codec::string(input.checkpoint_ref)),
        super::readback::field("generation", crate::codec::u64_value(input.generation)),
        super::readback::checks_value(&[
            "state-schema-compatible",
            "generation-created",
            "checkpoint-explicit",
            "migration-receipt-is-not-durability-proof",
        ]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    Ok(StateMigrationReceipt {
        receipt_ref,
        operation: input.operation,
        source_schema: input.source_schema.to_string(),
        target_schema: input.target_schema.to_string(),
        value,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceReadiness {
    pub readiness_ref: String,
    pub service_id: String,
    pub generation: u64,
    pub ready: bool,
    pub health: super::HealthState,
    pub value: preserves::IOValue,
}

/// Project canonical readiness for a concrete callback or lifecycle boundary.
/// Evidence identity does not grant activation, effect authority, or completion by itself.
pub fn service_readiness(
    manifest_ref: &str,
    extension_id: &str,
    service_id: &str,
    state: &super::LifecycleState,
    boundary_ref: &str,
) -> crate::failures::Result<ServiceReadiness> {
    let is_ready = state.phase == super::LifecyclePhase::Running && state.health == super::HealthState::Healthy;
    let action = if is_ready { "publish" } else { "withdraw" };
    let value = crate::codec::record("system-extension-readiness-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_READINESS_SCHEMA),
        super::readback::field("manifest-ref", crate::codec::string(manifest_ref)),
        super::readback::field("extension-id", crate::codec::string(extension_id)),
        super::readback::field("service-id", crate::codec::string(service_id)),
        super::readback::field("generation", crate::codec::u64_value(state.generation.get())),
        super::readback::field("phase", crate::codec::string(state.phase.as_str())),
        super::readback::field("health", crate::codec::string(state.health.as_str())),
        super::readback::field("ready", crate::codec::bool_value(is_ready)),
        super::readback::field("action", crate::codec::string(action)),
        super::readback::field("boundary-ref", crate::codec::string(boundary_ref)),
        super::readback::checks_value(&[
            "generation-fenced-readiness",
            "failed-or-stopped-withdrawn",
            "readiness-is-not-authority",
        ]),
    ]);
    let readiness_ref = crate::codec::canonical_hash(&value)?;
    Ok(ServiceReadiness {
        readiness_ref,
        service_id: service_id.to_string(),
        generation: state.generation.get(),
        ready: is_ready,
        health: state.health,
        value,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorStatus {
    pub extension_id: String,
    pub service_id: String,
    pub manifest_ref: String,
    pub generation: u64,
    pub phase: super::LifecyclePhase,
    pub execution_profile: super::ExecutionProfile,
    pub port_binding_refs: Vec<String>,
    pub resources: super::ResourceEnvelope,
    pub usage: super::ResourceUsage,
    pub health: super::HealthState,
    pub restart_attempts: u64,
    pub checkpoint_ref: Option<String>,
    pub last_lifecycle_ref: Option<String>,
    pub invocation_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorStatusRecord {
    pub status_ref: String,
    pub status: OperatorStatus,
    pub value: preserves::IOValue,
}

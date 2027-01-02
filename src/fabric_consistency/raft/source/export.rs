//! Lowers one environment policy of the Nickel registration export into the canonical policy
//! record the kernel parses. Evidence classes are written in sorted class order.

const POLICY_LABEL: &str = "consensus-engine-production-policy-v2";

/// The registration's `environment_policies` entry, as `nickel export --format json` writes it.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthoredPolicy {
    schema: String,
    policy_id: String,
    algorithm_profile: String,
    profile_version: String,
    implementation_id: String,
    environment: String,
    failure_model_ref: String,
    /// The startup source binding the policy admits: BLAKE3 of the runtime binding's
    /// `binding.json`, the `binding_ref` of every evidence bundle the policy binds.
    source_binding_ref: String,
    evidence: std::collections::BTreeMap<String, String>,
    rollback_posture: String,
}

/// The canonical policy value of `environment`'s policy in `registration`, checked by the
/// kernel parser. A policy without a `source_binding_ref` content ref is refused.
// r[impl molten.fabric_consistency.production_admission_decision]
// r[impl molten.fabric_consistency.production_admission_source_binding]
pub fn production_policy_value(
    registration: &serde_json::Value,
    environment: &str,
) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    if super::is_reserved_environment(environment) {
        return Err(invalid("a policy may not be exported for a reserved scope"));
    }
    let policies = registration
        .get("environment_policies")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| invalid("registration has no environment_policies array"))?;
    let mut matching = policies
        .iter()
        .filter(|policy| policy.get("environment").and_then(serde_json::Value::as_str) == Some(environment));
    let (Some(policy), None) = (matching.next(), matching.next()) else {
        return Err(invalid("registration must list exactly one policy for the environment"));
    };
    let policy: AuthoredPolicy = serde_json::from_value(policy.clone()).map_err(|error| invalid(&error.to_string()))?;
    let value = policy_value(&policy);
    molten_coordination_core::roster::parse_consensus_engine_production_policy(&value)
        .map_err(crate::failures::Failure::from_kernel)?;
    debug_assert!(!super::is_reserved_environment(environment));
    debug_assert_eq!(policy.environment, environment);
    Ok(value)
}

fn policy_value(policy: &AuthoredPolicy) -> molten_preserves_core::model::PackedValue {
    let evidence = policy
        .evidence
        .iter()
        .map(|(class, reference)| {
            molten_preserves_core::build::record("evidence-class", vec![
                molten_preserves_core::build::string(class),
                molten_preserves_core::build::string(reference),
            ])
        })
        .collect();
    debug_assert!(!policy.policy_id.is_empty());
    debug_assert!(!policy.environment.is_empty());
    molten_preserves_core::build::record(POLICY_LABEL, vec![
        molten_preserves_core::build::string(&policy.schema),
        text(crate::codec::FieldLabel("policy-id"), &policy.policy_id),
        text(crate::codec::FieldLabel("profile"), &policy.algorithm_profile),
        text(crate::codec::FieldLabel("version"), &policy.profile_version),
        text(crate::codec::FieldLabel("implementation"), &policy.implementation_id),
        text(crate::codec::FieldLabel("environment"), &policy.environment),
        text(crate::codec::FieldLabel("failure-model"), &policy.failure_model_ref),
        text(crate::codec::FieldLabel("source-binding"), &policy.source_binding_ref),
        field("evidence", molten_preserves_core::build::sequence(evidence)),
        text(crate::codec::FieldLabel("rollback"), &policy.rollback_posture),
    ])
}

fn field(label: &str, value: molten_preserves_core::model::PackedValue) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

fn text(label: crate::codec::FieldLabel<'_>, value: &str) -> molten_preserves_core::model::PackedValue {
    field(label.0, molten_preserves_core::build::string(value))
}

fn invalid(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("production policy export denied: {message}"))
}

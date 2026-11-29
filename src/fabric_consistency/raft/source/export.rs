//! Lowers one environment policy of the Nickel registration export into the canonical policy
//! record the kernel parses. Evidence classes are written in sorted class order.

const POLICY_LABEL: &str = "consensus-engine-production-policy-v1";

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
    evidence: std::collections::BTreeMap<String, String>,
    approval_window_seconds: u64,
    rollback_posture: String,
}

/// The canonical policy value of `environment`'s policy in `registration`, checked by the
/// kernel parser.
// r[impl molten.fabric_consistency.production_admission_decision]
pub fn production_policy_value(
    registration: &serde_json::Value,
    environment: &str,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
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
    molten_coordination_core::registry::parse_consensus_engine_production_policy(&value)
        .map_err(crate::error::Failure::from_kernel)?;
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
    molten_preserves_core::build::record(POLICY_LABEL, vec![
        molten_preserves_core::build::string(&policy.schema),
        text("policy-id", &policy.policy_id),
        text("profile", &policy.algorithm_profile),
        text("version", &policy.profile_version),
        text("implementation", &policy.implementation_id),
        text("environment", &policy.environment),
        text("failure-model", &policy.failure_model_ref),
        field("evidence", molten_preserves_core::build::sequence(evidence)),
        field("approval-window", molten_preserves_core::build::u64_value(policy.approval_window_seconds)),
        text("rollback", &policy.rollback_posture),
    ])
}

fn field(label: &str, value: molten_preserves_core::model::PackedValue) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

fn text(label: &str, value: &str) -> molten_preserves_core::model::PackedValue {
    field(label, molten_preserves_core::build::string(value))
}

fn invalid(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("production policy export denied: {message}"))
}

use super::*;

pub const FABRIC_OBSERVATION_PORT_ID: &str = "molten.fabric.observability";
pub const FABRIC_INTEGRITY_PORT_ID: &str = "molten.fabric.integrity";
pub const FABRIC_OBSERVABILITY_PORT_VERSION: &str = "v1";

pub(super) const PROFILE_RECORD: &str = "fabric-observation-profile-v1";
pub(super) const DESCRIPTOR_RECORD: &str = "fabric-metric-descriptor-v1";
pub(super) const SAMPLE_RECORD: &str = "fabric-metric-sample-v1";
pub(super) const EVENT_RECORD: &str = "fabric-observation-event-v1";
pub(super) const HEALTH_INPUT_RECORD: &str = "fabric-health-input-v1";
pub(super) const READINESS_POLICY_RECORD: &str = "fabric-readiness-policy-v1";
pub(super) const HEALTH_DECISION_RECORD: &str = "fabric-health-decision-v1";
pub(super) const INTEGRITY_PLAN_RECORD: &str = "fabric-integrity-plan-v1";
pub(super) const SCAN_OBSERVATION_RECORD: &str = "fabric-scan-observation-v1";
pub(super) const INTEGRITY_RESULT_RECORD: &str = "fabric-integrity-result-v1";
pub(super) const INTEGRITY_FINDING_RECORD: &str = "fabric-integrity-finding-v1";
pub(super) const ADAPTER_PROFILE_RECORD: &str = "fabric-observation-adapter-profile-v1";
pub(super) const ADAPTER_OUTCOME_RECORD: &str = "fabric-observation-adapter-outcome-v1";
pub(super) const ADAPTER_STATUS_RECORD: &str = "fabric-observation-adapter-status-v1";
pub(super) const SNAPSHOT_RECORD: &str = "fabric-observation-snapshot-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact<T> {
    pub artifact: T,
    pub artifact_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.fabric_observability.model]
pub fn observation_profile(profile: &ObservationProfile) -> crate::failures::Result<Artifact<ObservationProfile>> {
    let issues = validate_observation_profile(profile);
    require_valid("observation profile", &issues)?;
    artifact(profile.clone(), observation_profile_value(profile))
}

pub fn metric_descriptor(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
) -> crate::failures::Result<Artifact<MetricDescriptor>> {
    let issues = validate_metric_descriptor(profile, descriptor);
    require_valid("metric descriptor", &issues)?;
    artifact(descriptor.clone(), metric_descriptor_value(descriptor))
}

pub fn metric_sample(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
    sample: &MetricSample,
    as_of_tick: u64,
) -> crate::failures::Result<Artifact<MetricSample>> {
    let sanitized = validate_metric_sample(profile, descriptor, sample, as_of_tick)
        .map_err(|issues| validation_error("metric sample", &issues))?;
    artifact(sanitized.clone(), metric_sample_value(&sanitized))
}

pub fn observation_event(
    profile: &ObservationProfile,
    event: &ObservationEvent,
    as_of_tick: u64,
) -> crate::failures::Result<Artifact<ObservationEvent>> {
    let sanitized =
        validate_event(profile, event, as_of_tick).map_err(|issues| validation_error("observation event", &issues))?;
    artifact(sanitized.clone(), observation_event_value(&sanitized))
}

// r[impl molten.fabric_observability.health_scope]
pub fn health_input(
    profile: &ObservationProfile,
    input: &HealthInput,
    as_of_tick: u64,
) -> crate::failures::Result<Artifact<HealthInput>> {
    let mut issues = validate_observation_profile(profile);
    validate_health_input(profile, input, &mut issues);
    if as_of_tick > input.context.valid_until_tick {
        issues.push(ObservabilityIssue::ObservationStale(input.context.source_id.clone()));
    }
    require_valid("health input", &issues)?;
    artifact(input.clone(), health_input_value(input))
}

pub fn readiness_policy(
    profile: &ObservationProfile,
    policy: &ReadinessPolicy,
) -> crate::failures::Result<Artifact<ReadinessPolicy>> {
    let mut issues = validate_observation_profile(profile);
    validate_readiness_policy(profile, policy, &mut issues);
    require_valid("readiness policy", &issues)?;
    artifact(policy.clone(), readiness_policy_value(policy))
}

pub fn health_decision(decision: &HealthDecision) -> crate::failures::Result<Artifact<HealthDecision>> {
    artifact(decision.clone(), health_decision_value(decision))
}

fn observation_profile_value(profile: &ObservationProfile) -> preserves::IOValue {
    record(PROFILE_RECORD, vec![
        string(OBSERVATION_PROFILE_SCHEMA),
        field("profile-id", string(&profile.profile_id)),
        field("declared-profile-ref", string(&profile.profile_ref)),
        field("bounds", bounds_value(&profile.bounds)),
        field("redaction-rules", sequence(profile.redaction_rules.iter().map(redaction_rule_value).collect())),
        field("non-claims", non_claims_value(&profile.non_claims)),
        checks(&[
            "bounded-cardinality",
            "classified-redaction",
            "telemetry-is-not-authority",
        ]),
    ])
}

//! Validation of profiles, descriptors, contexts, samples, events and adapter profiles.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod fields;
mod views;

pub use views::*;

use super::*;

// r[impl molten.fabric_observability.model]
// r[impl molten.fabric_observability.bounds_redaction]
pub fn validate_observation_profile(profile: &ObservationProfile) -> Vec<ObservabilityIssue> {
    let mut issues = Vec::new();
    fields::validate_schema(
        fields::SchemaCheck {
            field: "observation-profile-schema",
            actual: &profile.schema,
            expected: OBSERVATION_PROFILE_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_token(crate::shared::FieldTag("observation-profile-id"), &profile.profile_id, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("observation-profile-ref"), &profile.profile_ref, &mut issues);
    fields::validate_bounds(&profile.bounds, &mut issues);
    fields::validate_redaction_rules(profile, &mut issues);
    fields::validate_non_claims(&profile.non_claims, &mut issues);
    issues
}

pub fn validate_metric_descriptor(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
) -> Vec<ObservabilityIssue> {
    let mut issues = validate_observation_profile(profile);
    fields::validate_schema(
        fields::SchemaCheck {
            field: "metric-descriptor-schema",
            actual: &descriptor.schema,
            expected: METRIC_DESCRIPTOR_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_token(crate::shared::FieldTag("metric-descriptor-id"), &descriptor.descriptor_id, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("metric-descriptor-ref"), &descriptor.descriptor_ref, &mut issues);
    fields::validate_ref(
        crate::shared::FieldTag("metric-descriptor-profile-ref"),
        &descriptor.profile_ref,
        &mut issues,
    );
    if descriptor.profile_ref != profile.profile_ref {
        issues.push(ObservabilityIssue::ProfileMismatch);
    }
    fields::validate_token(crate::shared::FieldTag("metric-name"), &descriptor.name, &mut issues);
    fields::validate_token(crate::shared::FieldTag("metric-unit"), &descriptor.unit, &mut issues);
    fields::validate_text(crate::shared::FieldTag("metric-description"), &descriptor.description, &mut issues);
    if descriptor.allowed_label_names.len() > profile.bounds.max_labels_per_sample {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("metric-allowed-label-names"));
    }
    fields::validate_sorted_unique_tokens("metric-allowed-label-names", &descriptor.allowed_label_names, &mut issues);
    if descriptor.kind == MetricKind::Counter && descriptor.aggregation != MetricAggregation::Sum {
        issues.push(ObservabilityIssue::CounterRequiresSum);
    }
    debug_assert!(!issues.is_empty() || descriptor.profile_ref == profile.profile_ref);
    debug_assert!(!issues.is_empty() || descriptor.allowed_label_names.len() <= profile.bounds.max_labels_per_sample);
    issues
}

pub fn validate_context(profile: &ObservationProfile, context: &ObservationContext) -> Vec<ObservabilityIssue> {
    let mut issues = Vec::new();
    fields::validate_token(crate::shared::FieldTag("observation-source-id"), &context.source_id, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("observation-source-ref"), &context.source_ref, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("observation-context-profile-ref"), &context.profile_ref, &mut issues);
    if context.profile_ref != profile.profile_ref {
        issues.push(ObservabilityIssue::ProfileMismatch);
    }
    if context.generation == 0 {
        issues.push(ObservabilityIssue::ZeroBound("observation-generation"));
    }
    if context.valid_until_tick < context.observed_tick {
        issues.push(ObservabilityIssue::ObservationStale(context.source_id.clone()));
    }
    fields::validate_ref(crate::shared::FieldTag("observation-resource-ref"), &context.resource_ref, &mut issues);
    fields::validate_refs("observation-evidence-refs", &context.evidence_refs, &mut issues);
    fields::validate_non_claims(&context.non_claims, &mut issues);
    issues
}

pub fn sanitize_metric_labels(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
    labels: &[MetricLabel],
) -> Result<Vec<MetricLabel>, Vec<ObservabilityIssue>> {
    let mut issues = validate_metric_descriptor(profile, descriptor);
    if labels.len() > profile.bounds.max_labels_per_sample {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("metric-labels"));
    }
    let mut names = alloc::collections::BTreeSet::new();
    let mut sanitized = Vec::with_capacity(labels.len());
    for label in labels {
        if let Some(label) = fields::validate_label(profile, descriptor, label, &mut names, &mut issues) {
            sanitized.push(label);
        }
    }
    sanitized.sort();
    if issues.is_empty() { Ok(sanitized) } else { Err(issues) }
}

pub fn validate_metric_sample(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
    sample: &MetricSample,
    as_of_tick: u64,
) -> Result<MetricSample, Vec<ObservabilityIssue>> {
    let mut issues = validate_context(profile, &sample.context);
    fields::validate_schema(
        fields::SchemaCheck {
            field: "metric-sample-schema",
            actual: &sample.schema,
            expected: METRIC_SAMPLE_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_ref(crate::shared::FieldTag("metric-sample-ref"), &sample.sample_ref, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("metric-sample-descriptor-ref"), &sample.descriptor_ref, &mut issues);
    if sample.descriptor_ref != descriptor.descriptor_ref {
        issues.push(ObservabilityIssue::DescriptorIncompatible);
    }
    if as_of_tick > sample.context.valid_until_tick {
        issues.push(ObservabilityIssue::ObservationStale(sample.context.source_id.clone()));
    }
    let labels = match sanitize_metric_labels(profile, descriptor, &sample.labels) {
        Ok(labels) => labels,
        Err(mut label_issues) => {
            issues.append(&mut label_issues);
            Vec::new()
        }
    };
    if issues.is_empty() {
        debug_assert_eq!(sample.descriptor_ref, descriptor.descriptor_ref);
        debug_assert!(as_of_tick <= sample.context.valid_until_tick);
        let mut sanitized = sample.clone();
        sanitized.labels = labels;
        Ok(sanitized)
    } else {
        Err(issues)
    }
}

pub fn validate_event(
    profile: &ObservationProfile,
    event: &ObservationEvent,
    as_of_tick: u64,
) -> Result<ObservationEvent, Vec<ObservabilityIssue>> {
    let mut issues = validate_context(profile, &event.context);
    fields::validate_schema(
        fields::SchemaCheck {
            field: "observation-event-schema",
            actual: &event.schema,
            expected: OBSERVATION_EVENT_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_ref(crate::shared::FieldTag("observation-event-ref"), &event.event_ref, &mut issues);
    fields::validate_token(crate::shared::FieldTag("observation-event-kind"), &event.event_kind, &mut issues);
    if event.detail.len() > profile.bounds.max_event_detail_bytes {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("event-detail-bytes"));
    }
    if fields::looks_sensitive(&event.detail) {
        issues.push(ObservabilityIssue::LabelRequiresRedaction("event-detail".to_string()));
    }
    if as_of_tick > event.context.valid_until_tick {
        issues.push(ObservabilityIssue::ObservationStale(event.context.source_id.clone()));
    }
    let event_descriptor = fields::event_attribute_descriptor(profile, event);
    let attributes = match sanitize_metric_labels(profile, &event_descriptor, &event.attributes) {
        Ok(attributes) => attributes,
        Err(mut attribute_issues) => {
            issues.append(&mut attribute_issues);
            Vec::new()
        }
    };
    if issues.is_empty() {
        debug_assert!(event.detail.len() <= profile.bounds.max_event_detail_bytes);
        debug_assert!(as_of_tick <= event.context.valid_until_tick);
        let mut sanitized = event.clone();
        sanitized.attributes = attributes;
        Ok(sanitized)
    } else {
        Err(issues)
    }
}

pub fn validate_adapter_profile(
    observation_profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
) -> Vec<ObservabilityIssue> {
    let mut issues = validate_observation_profile(observation_profile);
    fields::validate_schema(
        fields::SchemaCheck {
            field: "observation-adapter-profile-schema",
            actual: &adapter.schema,
            expected: OBSERVATION_ADAPTER_PROFILE_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_token(crate::shared::FieldTag("observation-adapter-id"), &adapter.adapter_id, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("observation-adapter-ref"), &adapter.adapter_ref, &mut issues);
    fields::validate_ref(crate::shared::FieldTag("observation-adapter-profile-ref"), &adapter.profile_ref, &mut issues);
    if adapter.profile_ref != observation_profile.profile_ref {
        issues.push(ObservabilityIssue::ProfileMismatch);
    }
    if adapter.max_queued_bytes == 0 {
        issues.push(ObservabilityIssue::ZeroBound("adapter-max-queued-bytes"));
    }
    if adapter.max_queued_bytes > observation_profile.bounds.max_queued_bytes {
        issues.push(ObservabilityIssue::QueueBoundExceeded);
    }
    if adapter.expiry_ticks == 0 {
        issues.push(ObservabilityIssue::ZeroBound("adapter-timeout-ticks"));
    }
    fields::validate_refs("observation-adapter-evidence-refs", &adapter.evidence_refs, &mut issues);
    fields::validate_non_claims(&adapter.non_claims, &mut issues);
    debug_assert!(!issues.is_empty() || adapter.profile_ref == observation_profile.profile_ref);
    debug_assert!(!issues.is_empty() || adapter.max_queued_bytes > 0);
    issues
}

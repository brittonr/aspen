//! Field-level checks shared by every record validator.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const SECRET_PREFIX: &str = "secret:";
const TOKEN_PREFIX: &str = "token:";
const TICKET_PREFIX: &str = "iroh-ticket:";
const PRIVATE_KEY_MARKER: &str = "-----begin private key";
const UNIX_ABSOLUTE_PATH_PREFIX: &str = "/";

pub(super) fn validate_bounds(bounds: &ObservationBounds, issues: &mut impl VecSink<ObservabilityIssue>) {
    validate_collection_bounds(bounds, issues);
    if bounds.max_queued_bytes == 0 {
        issues.push_item(ObservabilityIssue::ZeroBound("max-queued-bytes"));
    }
    if bounds.min_export_cadence_ticks == 0 {
        issues.push_item(ObservabilityIssue::ZeroBound("min-export-interval-ticks"));
    }
}

fn validate_collection_bounds(bounds: &ObservationBounds, issues: &mut impl VecSink<ObservabilityIssue>) {
    for (field, value) in [
        ("max-descriptors", bounds.max_descriptors),
        ("max-labels-per-sample", bounds.max_labels_per_sample),
        ("max-label-name-bytes", bounds.max_label_name_bytes),
        ("max-label-value-bytes", bounds.max_label_value_bytes),
        ("max-series", bounds.max_series),
        ("max-events", bounds.max_events),
        ("max-event-detail-bytes", bounds.max_event_detail_bytes),
        ("max-snapshots", bounds.max_snapshots),
        ("max-scan-items", bounds.max_scan_items),
        ("max-findings", bounds.max_findings),
        ("max-diagnostics", bounds.max_diagnostics),
    ] {
        if value == 0 {
            issues.push_item(ObservabilityIssue::ZeroBound(field));
        }
    }
}

pub(super) fn validate_redaction_rules(profile: &ObservationProfile, issues: &mut impl VecSink<ObservabilityIssue>) {
    let mut keys = alloc::collections::BTreeSet::new();
    for rule in &profile.redaction_rules {
        validate_token(crate::shared::FieldTag("redaction-label-name"), &rule.label_name, issues);
        if !rule.class.requires_redaction() {
            issues.push_item(ObservabilityIssue::RedactionRuleMissing(rule.label_name.clone()));
        }
        if !valid_redaction_marker(&rule.marker) {
            issues.push_item(ObservabilityIssue::RedactionMarkerInvalid(rule.label_name.clone()));
        }
        if !keys.insert((rule.label_name.clone(), rule.class)) {
            issues.push_item(ObservabilityIssue::DuplicateValue("redaction-rules"));
        }
    }
}

/// Checks one label and returns its exportable form: the label itself, its redaction marker, or
/// `None` when it cannot be exported.
pub(super) fn validate_label(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
    label: &MetricLabel,
    names: &mut alloc::collections::BTreeSet<String>,
    issues: &mut impl VecSink<ObservabilityIssue>,
) -> Option<MetricLabel> {
    validate_label_shape(profile, descriptor, label, names, issues);
    if label.class == LabelClass::Public && looks_sensitive(&label.value) {
        issues.push_item(ObservabilityIssue::LabelRequiresRedaction(label.name.clone()));
        return None;
    }
    if !label.class.requires_redaction() {
        return Some(label.clone());
    }
    redact_label(profile, label, issues)
}

fn validate_label_shape(
    profile: &ObservationProfile,
    descriptor: &MetricDescriptor,
    label: &MetricLabel,
    names: &mut alloc::collections::BTreeSet<String>,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if !names.insert(label.name.clone()) {
        issues.push_item(ObservabilityIssue::DuplicateValue("metric-label-name"));
    }
    if label.name.is_empty()
        || label.name.len() > profile.bounds.max_label_name_bytes
        || !crate::fabric::valid_fabric_token(&label.name)
    {
        issues.push_item(ObservabilityIssue::MalformedToken("metric-label-name"));
    }
    if !descriptor.allowed_label_names.contains(&label.name) {
        issues.push_item(ObservabilityIssue::UnsupportedLabel(label.name.clone()));
    }
    if label.value.len() > profile.bounds.max_label_value_bytes {
        issues.push_item(ObservabilityIssue::LabelValueTooLarge(label.name.clone()));
    }
}

fn redact_label(
    profile: &ObservationProfile,
    label: &MetricLabel,
    issues: &mut impl VecSink<ObservabilityIssue>,
) -> Option<MetricLabel> {
    match profile
        .redaction_rules
        .iter()
        .find(|rule| rule.label_name == label.name && rule.class == label.class)
    {
        Some(rule) => Some(MetricLabel {
            name: label.name.clone(),
            value: rule.marker.clone(),
            class: LabelClass::Redacted,
        }),
        None => {
            issues.push_item(ObservabilityIssue::RedactionRuleMissing(label.name.clone()));
            None
        }
    }
}

pub(super) fn event_attribute_descriptor(profile: &ObservationProfile, event: &ObservationEvent) -> MetricDescriptor {
    let mut names = event.attributes.iter().map(|attribute| attribute.name.clone()).collect::<Vec<_>>();
    names.sort();
    names.dedup();
    MetricDescriptor {
        schema: METRIC_DESCRIPTOR_SCHEMA.to_string(),
        descriptor_id: format!("{}-attributes", event.event_kind),
        descriptor_ref: event.event_ref.clone(),
        profile_ref: profile.profile_ref.clone(),
        name: "event_attributes".to_string(),
        unit: "event".to_string(),
        kind: MetricKind::Gauge,
        aggregation: MetricAggregation::Last,
        allowed_label_names: names,
        description: "bounded event attributes".to_string(),
    }
}

pub(super) fn validate_non_claims(claims: &[ObservabilityNonClaim], issues: &mut impl VecSink<ObservabilityIssue>) {
    if claims.len() != REQUIRED_OBSERVABILITY_NON_CLAIMS.len() {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("observability-non-claims"));
    }
    let supplied = claims.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if supplied.len() != claims.len() {
        issues.push_item(ObservabilityIssue::DuplicateValue("observability-non-claim"));
    }
    for required in REQUIRED_OBSERVABILITY_NON_CLAIMS {
        if !supplied.contains(&required) {
            issues.push_item(ObservabilityIssue::MissingNonClaim(required.as_str()));
        }
    }
}

pub(super) fn validate_sorted_unique_tokens(
    field: &'static str,
    values: &[String],
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if values.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ObservabilityIssue::DuplicateValue(field));
    }
    for value in values {
        validate_token(crate::shared::FieldTag(field), value, issues);
    }
}

pub(super) fn validate_refs(field: &'static str, refs: &[String], issues: &mut impl VecSink<ObservabilityIssue>) {
    if refs.len() > MAX_OBSERVATION_REFS {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded(field));
    }
    if refs.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ObservabilityIssue::DuplicateValue(field));
    }
    for reference in refs {
        validate_ref(crate::shared::FieldTag(field), reference, issues);
    }
}

pub(super) struct SchemaCheck<'a> {
    pub(super) field: &'static str,
    pub(super) actual: &'a str,
    pub(super) expected: &'a str,
}

pub(super) fn validate_schema(check: SchemaCheck<'_>, issues: &mut impl VecSink<ObservabilityIssue>) {
    if check.actual != check.expected {
        issues.push_item(ObservabilityIssue::SchemaMismatch(check.field));
    }
}

pub(super) fn validate_token(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if value.is_empty() {
        issues.push_item(ObservabilityIssue::EmptyField(field.0));
    } else if value.len() > MAX_OBSERVATION_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(ObservabilityIssue::MalformedToken(field.0));
    }
}

pub(super) fn validate_text(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if value.is_empty() {
        issues.push_item(ObservabilityIssue::EmptyField(field.0));
    } else if value.len() > MAX_OBSERVATION_TEXT_BYTES || value.chars().any(char::is_control) {
        issues.push_item(ObservabilityIssue::MalformedToken(field.0));
    }
}

pub(super) fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<ObservabilityIssue>) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(ObservabilityIssue::MalformedRef(field.0));
    }
}

pub(super) fn looks_sensitive(value: &str) -> bool {
    let normalized = value.to_ascii_lowercase();
    normalized.starts_with(SECRET_PREFIX)
        || normalized.starts_with(TOKEN_PREFIX)
        || normalized.starts_with(TICKET_PREFIX)
        || normalized.starts_with(UNIX_ABSOLUTE_PATH_PREFIX)
        || normalized.contains(PRIVATE_KEY_MARKER)
}

fn valid_redaction_marker(marker: &str) -> bool {
    !marker.is_empty()
        && marker.len() <= MAX_OBSERVATION_TEXT_BYTES
        && crate::fabric::valid_fabric_token(marker)
        && !looks_sensitive(marker)
}

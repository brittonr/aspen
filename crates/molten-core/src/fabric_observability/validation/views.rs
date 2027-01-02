//! Validation of exported snapshots and snapshot batches.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_snapshot_batch(
    profile: &ObservationProfile,
    snapshots: &[ObservationSnapshot],
    as_of_tick: u64,
) -> Vec<ObservabilityIssue> {
    let mut issues = Vec::with_capacity(snapshots.len());
    if snapshots.len() > profile.bounds.max_snapshots {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("observation-snapshots"));
    }
    let mut identities = alloc::collections::BTreeSet::new();
    let mut prior_tick: Option<u64> = None;
    for snapshot in snapshots {
        issues.extend(validate_snapshot(profile, snapshot, as_of_tick));
        if !identities.insert((snapshot.snapshot_id.clone(), snapshot.generation)) {
            issues.push(ObservabilityIssue::DuplicateValue("observation-snapshot-identity"));
        }
        if let Some(previous_tick) = prior_tick {
            match previous_tick.checked_add(profile.bounds.min_export_cadence_ticks) {
                Some(next_tick) if snapshot.as_of_tick < next_tick => {
                    issues.push(ObservabilityIssue::ExportFrequencyExceeded);
                }
                Some(_) => {}
                None => issues.push(ObservabilityIssue::ArithmeticOverflow),
            }
        }
        prior_tick = Some(snapshot.as_of_tick);
    }
    debug_assert!(identities.len() <= snapshots.len());
    debug_assert!(!issues.is_empty() || snapshots.len() <= profile.bounds.max_snapshots);
    issues
}

pub fn validate_snapshot(
    profile: &ObservationProfile,
    snapshot: &ObservationSnapshot,
    as_of_tick: u64,
) -> Vec<ObservabilityIssue> {
    let mut issues = validate_observation_profile(profile);
    fields::validate_schema(
        fields::SchemaCheck {
            field: "observation-snapshot-schema",
            actual: &snapshot.schema,
            expected: OBSERVATION_SNAPSHOT_SCHEMA,
        },
        &mut issues,
    );
    fields::validate_token(crate::shared::FieldTag("observation-snapshot-id"), &snapshot.snapshot_id, &mut issues);
    fields::validate_ref(
        crate::shared::FieldTag("observation-snapshot-profile-ref"),
        &snapshot.profile_ref,
        &mut issues,
    );
    if snapshot.profile_ref != profile.profile_ref {
        issues.push(ObservabilityIssue::ProfileMismatch);
    }
    if snapshot.generation == 0 {
        issues.push(ObservabilityIssue::ZeroBound("observation-snapshot-generation"));
    }
    if snapshot.valid_until_tick < snapshot.as_of_tick || as_of_tick > snapshot.valid_until_tick {
        issues.push(ObservabilityIssue::ObservationStale(snapshot.snapshot_id.clone()));
    }
    if snapshot.series.len() > profile.bounds.max_series {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("snapshot-series"));
    }
    validate_snapshot_series(profile, &snapshot.series, &mut issues);
    if snapshot.event_refs.len() > profile.bounds.max_events {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("snapshot-events"));
    }
    for (field, refs) in [
        ("snapshot-event-refs", snapshot.event_refs.as_slice()),
        ("snapshot-health-refs", snapshot.health_refs.as_slice()),
        ("snapshot-integrity-result-refs", snapshot.integrity_result_refs.as_slice()),
        ("snapshot-adapter-outcome-refs", snapshot.adapter_outcome_refs.as_slice()),
        ("snapshot-evidence-refs", snapshot.evidence_refs.as_slice()),
    ] {
        fields::validate_refs(field, refs, &mut issues);
    }
    fields::validate_non_claims(&snapshot.non_claims, &mut issues);
    debug_assert!(!issues.is_empty() || snapshot.profile_ref == profile.profile_ref);
    debug_assert!(!issues.is_empty() || snapshot.generation > 0);
    issues
}

fn validate_snapshot_series(
    profile: &ObservationProfile,
    series: &[AggregatedSeries],
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    let mut identities = alloc::collections::BTreeSet::new();
    for item in series {
        if !identities.insert(item.identity.clone()) {
            issues.push_item(ObservabilityIssue::DuplicateValue("snapshot-series-identity"));
        }
        fields::validate_ref(
            crate::shared::FieldTag("snapshot-series-descriptor-ref"),
            &item.identity.descriptor_ref,
            issues,
        );
        fields::validate_token(crate::shared::FieldTag("snapshot-series-descriptor-id"), &item.descriptor_id, issues);
        fields::validate_token(crate::shared::FieldTag("snapshot-series-metric-name"), &item.metric_name, issues);
        fields::validate_token(crate::shared::FieldTag("snapshot-series-unit"), &item.unit, issues);
        validate_series_labels(profile, &item.identity.labels, issues);
        fields::validate_refs("snapshot-source-sample-refs", &item.source_sample_refs, issues);
    }
}

fn validate_series_labels(
    profile: &ObservationProfile,
    labels: &[MetricLabel],
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if labels.len() > profile.bounds.max_labels_per_sample {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("snapshot-series-labels"));
    }
    for label in labels {
        if !matches!(label.class, LabelClass::Public | LabelClass::Redacted)
            || (label.class == LabelClass::Public && fields::looks_sensitive(&label.value))
        {
            issues.push_item(ObservabilityIssue::LabelRequiresRedaction(label.name.clone()));
        }
        if label.value.len() > profile.bounds.max_label_value_bytes {
            issues.push_item(ObservabilityIssue::LabelValueTooLarge(label.name.clone()));
        }
    }
}

//! Bounded canonical evidence: every payload kind validates and has its own material, material
//! binds every field it records, a fast-commit range stays one bounded record, and each malformed
//! payload is rejected offline.

pub(super) mod fixtures;
mod measure;
mod rejections;

type Material = crate::acceleration::ledger::Material;
type Payload = fixtures::Payload;
type Record = fixtures::Record;

fn material_size(material: &Material) -> usize {
    match material {
        Material::Record { fields, .. } | Material::Sequence(fields) => {
            1 + fields.iter().map(material_size).sum::<usize>()
        }
        Material::Symbol(_) | Material::Text(_) | Material::Count(_) | Material::Flag(_) => 1,
    }
}

fn label(material: &Material) -> &'static str {
    match material {
        Material::Record { label, .. } => label,
        other => panic!("not a record: {other:?}"),
    }
}

/// Assert that every mutation of `base` changes its canonical material.
fn assert_binds(base: &Record, mutations: &[fn(&mut Record)]) {
    let original = base.canonical_material();
    for (index, mutate) in mutations.iter().enumerate() {
        let mut changed = base.clone();
        mutate(&mut changed);
        assert_ne!(changed.canonical_material(), original, "mutation {index} is not bound");
    }
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn every_payload_kind_validates_with_its_own_canonical_material() {
    let records = fixtures::every_kind();
    let mut labels = std::collections::BTreeSet::new();
    for record in &records {
        assert_eq!(record.validate(&fixtures::resources()), Vec::new(), "{record:?}");
        assert_eq!(record.canonical_material(), record.clone().canonical_material());
        assert_eq!(label(&record.canonical_material()), "fastpath-acceleration-evidence");
        assert!(labels.insert(label(&record.payload.canonical_material())));
    }
    assert_eq!(labels.len(), records.len());
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn material_binds_the_scope_epochs_admission_link_and_non_claims() {
    let base = fixtures::record(Payload::FastCommitRange(fixtures::range()));
    assert_binds(&base, &[
        |record| record.scope.group_ref.push('x'),
        |record| record.scope.service_profile_ref.push('x'),
        |record| record.scope.acceleration.version += 1,
        |record| record.scope.generation += 1,
        |record| record.scope.base.implementation_profile.push('x'),
        |record| record.scope.base.implementation_ref.push('x'),
        |record| record.scope.environment_ref.push('x'),
        |record| record.scope.config_epoch += 1,
        |record| record.scope.fencing_epoch += 1,
        |record| record.admission_ref = None,
        |record| _ = record.non_claims.insert("extra".to_owned()),
    ]);
}

/// Recovery evidence binds the views, the ordered recovery set, the original-path marker, and the
/// resulting commit boundary, so it validates offline as one record.
// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn recovery_material_binds_views_order_marker_and_commit_boundary() {
    fn evidence_of(record: &mut Record) -> &mut crate::acceleration::ledger::RecoveryEvidence {
        let Payload::Recovery(evidence) = &mut record.payload else {
            panic!("recovery fixture");
        };
        evidence
    }
    let base = fixtures::record(Payload::Recovery(fixtures::recovery()));
    assert_binds(&base, &[
        |record| evidence_of(record).last_normal_view -= 1,
        |record| evidence_of(record).resumed_view += 1,
        |record| evidence_of(record).base_term += 1,
        |record| evidence_of(record).ordered.swap(0, 1),
        |record| _ = evidence_of(record).ordered.pop(),
        |record| evidence_of(record).marker_ref.push('x'),
        |record| evidence_of(record).marker_index += 1,
    ]);
}

/// A range summarizes any number of fast commits in one fixed-size record: no per-acknowledgement
/// material exists to grow with it.
// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn a_fast_commit_range_stays_one_bounded_record() {
    let narrow = fixtures::record(Payload::FastCommitRange(crate::acceleration::ledger::CommitRange {
        last_sequence: 0,
        first_sequence: 0,
        fast_committed: 1,
        ..fixtures::range()
    }));
    let wide = fixtures::record(Payload::FastCommitRange(crate::acceleration::ledger::CommitRange {
        first_sequence: 0,
        last_sequence: u64::MAX - 1,
        fast_committed: u64::MAX,
        ..fixtures::range()
    }));
    for record in [&narrow, &wide] {
        assert_eq!(record.validate(&fixtures::resources()), Vec::new());
    }
    assert_eq!(material_size(&narrow.canonical_material()), material_size(&wide.canonical_material()));
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn admission_evidence_records_the_decision_and_its_reasons() {
    let admitted = fixtures::admission();
    assert_eq!(admitted.outcome, crate::acceleration::ledger::AdmissionOutcome::Admitted);
    assert_eq!(admitted.issues, Vec::new());
    let mut disabled = super::fixtures::descriptor(crate::tests::support::THREE_NODES);
    disabled.enablement = crate::acceleration::blueprint::EnablementPosture::Disabled;
    disabled.fallback = crate::acceleration::blueprint::FallbackPolicy::Deny;
    let decision = super::fixtures::admit(&disabled, &super::fixtures::group(crate::tests::support::THREE_NODES));
    let denied = crate::acceleration::ledger::AdmissionEvidence::observe(
        &decision,
        disabled.environment.selection,
        &super::berth::fixtures::replica(crate::tests::support::THREE_NODES),
    );
    assert_eq!(denied.outcome, crate::acceleration::ledger::AdmissionOutcome::Denied);
    assert_eq!(denied.issues, vec![crate::acceleration::compose::CompatibilityIssue::Disabled]);
    assert_eq!(fixtures::issues_of(Payload::Admission(denied.clone())), Vec::new());
    let encoded = fixtures::record(Payload::Admission(denied)).canonical_material();
    assert_ne!(encoded, fixtures::record(Payload::Admission(admitted)).canonical_material());
}

/// Under `test-fixtures`, admission evidence records the experimental loopback selection as its
/// own selection, never as `live`.
// r[verify molten.consensus.fast_path_acceleration.evidence]
#[cfg(feature = "test-fixtures")]
#[test]
fn experimental_loopback_selection_encodes_distinctly_from_live() {
    let mut live = fixtures::admission();
    live.selection = crate::envelope::SelectionMode::Live;
    let mut harness = live.clone();
    harness.selection = crate::envelope::SelectionMode::ExperimentalLoopbackHarness;
    assert_eq!(fixtures::issues_of(Payload::Admission(harness.clone())), Vec::new());
    let encoded = fixtures::record(Payload::Admission(harness)).canonical_material();
    assert_ne!(encoded, fixtures::record(Payload::Admission(live)).canonical_material());
}

/// Whatever the bounds, a commit range validates exactly when it is ordered and its fast-commit
/// count lies within its span.
// r[verify molten.consensus.fast_path_acceleration.evidence]
#[hegel::test(test_cases = 128)]
fn hegel_commit_ranges_validate_exactly_when_ordered_and_counted(tc: hegel::TestCase) {
    let bound = 64_u64;
    let first = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(bound));
    let last = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(bound));
    let count = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(bound + 1));
    let range = crate::acceleration::ledger::CommitRange {
        first_sequence: first,
        last_sequence: last,
        fast_committed: count,
        ..fixtures::range()
    };
    let is_valid = first <= last && count >= 1 && count <= last - first + 1;
    assert_eq!(fixtures::issues_of(Payload::FastCommitRange(range)).is_empty(), is_valid, "{range:?}");
}

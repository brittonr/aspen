use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn reference(label: &str) -> String {
    content_ref(label.as_bytes())
}

fn source() -> ExternalOriginDescriptor {
    standard_source_descriptor(reference("doltlite-build"))
}

fn rows() -> Vec<SemanticLedgerRow> {
    vec![
        SemanticLedgerRow {
            key: "alpha".to_string(),
            value: "one".to_string(),
        },
        SemanticLedgerRow {
            key: "beta".to_string(),
            value: "two".to_string(),
        },
    ]
}

fn observation_input(
    case: ExternalCaseKind,
    branch: Option<&str>,
    rows: Vec<SemanticLedgerRow>,
    outcome: ExternalOutcome,
    backend_root: Option<&str>,
) -> ExternalSightingInput {
    ExternalSightingInput {
        adapter_ref: reference("adapter"),
        case,
        branch: branch.map(str::to_string),
        rows,
        outcome,
        backend_root: backend_root.map(str::to_string),
        diagnostics: Vec::new(),
    }
}

// r[verify molten.world_state_oracle.source]
#[test]
fn exact_source_admits_and_remote_or_pin_drift_denies() {
    let valid = source();
    assert!(validate_source_descriptor(&valid).is_empty());

    let mut remote = valid.clone();
    remote.remotes_enabled = true;
    assert!(validate_source_descriptor(&remote).contains(&ExternalError::RemoteSupportEnabled));

    let mut missing_pin = valid.clone();
    missing_pin.build_ref.clear();
    assert!(validate_source_descriptor(&missing_pin).contains(&ExternalError::MalformedReference(String::new())));

    let mut build_drift = valid.clone();
    build_drift.build_inputs.pop();
    assert!(validate_source_descriptor(&build_drift).contains(&ExternalError::BuildInputMismatch));

    let mut stale = valid;
    stale.revision = "moving-main".to_string();
    assert!(validate_source_descriptor(&stale).contains(&ExternalError::SourceMismatch));
}

// r[verify molten.world_state_oracle.compatibility]
#[test]
fn compatibility_ledger_is_closed_and_exception_counts_cannot_grow() {
    let rows = standard_compatibility_rows();
    let summary = validate_compatibility_rows(&rows, STANDARD_COMPATIBILITY_LIMITS).expect("ledger");
    assert_eq!(summary.compatible, 8);
    assert_eq!(summary.adapted, 2);
    assert_eq!(summary.intentional, 7);
    assert_eq!(summary.unsupported, 1);
    assert_eq!(summary.engine_gap, 0);

    let mut missing_issue = rows.clone();
    missing_issue
        .iter_mut()
        .find(|row| row.status == InteropStatus::Unsupported)
        .expect("unsupported row")
        .issue = None;
    assert!(
        validate_compatibility_rows(&missing_issue, STANDARD_COMPATIBILITY_LIMITS)
            .expect_err("missing issue")
            .iter()
            .any(|issue| matches!(issue, ExternalError::CompatibilityIssueMissing(_)))
    );

    let limits = InteropLimits {
        max_unsupported: 0,
        ..STANDARD_COMPATIBILITY_LIMITS
    };
    assert!(
        validate_compatibility_rows(&rows, limits)
            .expect_err("exception growth")
            .contains(&ExternalError::CompatibilityLimitExceeded(InteropStatus::Unsupported))
    );
}

// r[verify molten.world_state_oracle.observations]
#[test]
fn observation_identity_is_sorted_bounded_and_backend_separated() {
    let mut input = rows();
    input.reverse();
    let observation = build_external_observation(
        &source(),
        observation_input(
            ExternalCaseKind::HistoryIndependentState,
            Some("main"),
            input,
            ExternalOutcome::EqualState,
            Some("doltlite-backend-root"),
        ),
    )
    .expect("observation");
    assert_eq!(observation.rows, rows());
    assert!(validate_observation(&observation, ExternalBounds::standard(), RefCheck::Required).is_empty());
    assert!(!observation.backend_root_is_global_identity);

    let mut overclaim = observation;
    overclaim.backend_root_is_global_identity = true;
    assert!(
        validate_observation(&overclaim, ExternalBounds::standard(), RefCheck::Optional)
            .contains(&ExternalError::BackendIdentityOverclaim)
    );
}

// r[verify molten.world_state_oracle.observations]
#[test]
fn differential_comparison_ignores_backend_hash_spelling_and_reports_first_semantic_drift() {
    let expected = build_external_observation(
        &source(),
        observation_input(
            ExternalCaseKind::BranchIsolation,
            Some("feature"),
            rows(),
            ExternalOutcome::Applied,
            Some("backend-a"),
        ),
    )
    .expect("expected");
    let observed = build_external_observation(
        &source(),
        observation_input(
            ExternalCaseKind::BranchIsolation,
            Some("feature"),
            rows(),
            ExternalOutcome::Applied,
            Some("backend-b"),
        ),
    )
    .expect("observed");
    let agreement = compare_external_observations(&expected, &observed).expect("agreement");
    assert_eq!(agreement.decision, ComparisonDecision::Agreement);
    assert!(!agreement.backend_roots_compared_as_global);

    let prolly =
        project_external_evidence(ExternalConsumer::ProllyPilot, &observed, &agreement).expect("Prolly handoff");
    let benchmark =
        project_external_evidence(ExternalConsumer::WorldBenchmark, &observed, &agreement).expect("benchmark handoff");
    assert_ne!(prolly.projection_ref, benchmark.projection_ref);
    assert!(validate_external_view(&prolly).is_empty());
    assert!(!prolly.backend_root_included);
    assert!(!prolly.authority_granted);
    assert!(!prolly.correctness_proven);

    let mut overclaim = prolly;
    overclaim.authority_granted = true;
    assert!(validate_external_view(&overclaim).contains(&ExternalError::ProjectionOverclaim));

    let mut crossed_comparison = agreement.clone();
    crossed_comparison.observed_ref = reference("other-observation");
    assert!(
        project_external_evidence(ExternalConsumer::WorldBenchmark, &observed, &crossed_comparison)
            .expect_err("crossed comparison")
            .contains(&ExternalError::ProjectionComparisonMismatch)
    );

    let mut changed_rows = rows();
    changed_rows[1].value = "changed".to_string();
    let changed = build_external_observation(
        &source(),
        observation_input(
            ExternalCaseKind::BranchIsolation,
            Some("feature"),
            changed_rows,
            ExternalOutcome::Applied,
            None,
        ),
    )
    .expect("changed");
    let divergence = compare_external_observations(&expected, &changed).expect("divergence");
    assert_eq!(divergence.decision, ComparisonDecision::Divergence);
    assert_eq!(divergence.first_divergence.as_deref(), Some("rows[1]"));
}

//! The mapping table against its own projection, and service demand admission.

use super::union::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Default, PartialEq, Eq)]
struct AssertionKeys {
    started: Vec<String>,
    ready: Vec<String>,
    failed: Vec<String>,
    complete: Vec<String>,
}

impl AssertionKeys {
    fn new(bound: usize) -> Self {
        Self {
            started: Vec::with_capacity(bound),
            ready: Vec::with_capacity(bound),
            failed: Vec::with_capacity(bound),
            complete: Vec::with_capacity(bound),
        }
    }

    fn record(&mut self, key: String, flags: [bool; 4]) {
        let [started, ready, failed, complete] = flags;
        let lists = [&mut self.started, &mut self.ready, &mut self.failed, &mut self.complete];
        for (list, flagged) in lists.into_iter().zip([started, ready, failed, complete]) {
            if flagged {
                list.push(key.clone());
            }
        }
    }
}

fn row_key(row: &ServiceStateMappingRow) -> String {
    format!("{}:{}", row.vocabulary.as_str(), row.local_value)
}

fn projected_flags(row: &ServiceStateMappingRow) -> [bool; 4] {
    let projected = project_row(row, row.is_normal_finish());
    [
        projected.contains(&ServiceStateAssertion::Started),
        projected.contains_ready(),
        projected.values().contains(&ServiceStateAssertion::Failed),
        projected.contains_complete(),
    ]
}

fn row_flags(row: &ServiceStateMappingRow) -> [bool; 4] {
    [
        row.is_started(),
        row.is_ready(),
        row.is_failed(),
        row.is_normal_finish(),
    ]
}

fn keys(rows: &[ServiceStateMappingRow], flags: fn(&ServiceStateMappingRow) -> [bool; 4]) -> AssertionKeys {
    let mut keys = AssertionKeys::new(rows.len());
    for row in rows {
        keys.record(row_key(row), flags(row));
    }
    keys
}

#[test]
fn mapping_table_matches_every_local_value() {
    // r[verify molten.runtime_spine.service_state_union]
    for row in service_state_mapping() {
        assert_eq!(projected_flags(row), row_flags(row), "mapping mismatch for {}", row_key(row));
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn mapping_table_reverse_rows_match_the_forward_projection() {
    let rows = service_state_mapping();
    let projected = keys(rows, projected_flags);
    let flagged = keys(rows, row_flags);
    assert_eq!(projected, flagged);
    assert_eq!(projected.ready, vec![
        "lifecycle:ready".to_string(),
        "extension:running".to_string(),
        "extension:checkpointing".to_string(),
        "readiness:ready".to_string(),
    ]);
    assert_eq!(projected.failed, vec![
        "lifecycle:failed".to_string(),
        "extension:failed".to_string(),
        "extension:quarantined".to_string(),
        "readiness:failed".to_string(),
    ]);
    assert_eq!(projected.complete, vec!["lifecycle:stopped".to_string(), "extension:stopped".to_string()]);
}

struct DemandRefs {
    demand: String,
    manifest: String,
    dependency: String,
    authority: String,
    resource: String,
    evidence: String,
}

impl DemandRefs {
    fn new(suffix: &str) -> Self {
        let named = |name: &str| content_ref_from_bytes(format!("{name}{suffix}").as_bytes());
        Self {
            demand: named("service-demand"),
            manifest: named("service-manifest"),
            dependency: named(if suffix.is_empty() {
                "database-ready"
            } else {
                "migration-ready"
            }),
            authority: named("service-authority"),
            resource: named("service-resource"),
            evidence: named("service-evidence"),
        }
    }

    fn evaluate(&self, requirement: ServiceRequirement, assertions: &ServiceAssertionSet) -> ServiceDemandEvaluation {
        evaluate_service_demand(&ServiceDemandEvaluationInput {
            service_id: "service:frontend",
            demand_ref: &self.demand,
            manifest_ref: &self.manifest,
            dependencies: &[ServiceDependencyInput {
                dependency_ref: &self.dependency,
                requirement,
                assertions,
            }],
            authority_refs: core::slice::from_ref(&self.authority),
            resource_refs: core::slice::from_ref(&self.resource),
            evidence_refs: core::slice::from_ref(&self.evidence),
        })
        .expect("service demand evaluation")
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_demand_waits_without_start_until_dependencies_are_ready() {
    let refs = DemandRefs::new("");
    let wait = refs.evaluate(ServiceRequirement::Ready, &assertions(Vec::new()));
    assert_eq!(wait.decision, "wait");
    assert_eq!(wait.lifecycle_kind, "dependency-wait");
    assert!(!wait.start_side_effect_admitted);
    assert!(wait.readiness_assertion.is_none());
    assert_eq!(wait.diagnostics, vec![format!(
        "service dependency readiness missing {} for ready",
        refs.dependency
    )]);

    let ready_assertions = assertions(vec![ServiceStateAssertion::Started, ServiceStateAssertion::Ready]);
    let ready = refs.evaluate(ServiceRequirement::Ready, &ready_assertions);
    assert_eq!(ready.decision, "pass");
    assert_eq!(ready.lifecycle_kind, "start");
    assert!(ready.start_side_effect_admitted);
    assert!(ready.readiness_assertion.is_some());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn dependent_waits_for_up_until_the_dependency_completes() {
    let refs = DemandRefs::new("-up");
    let running = assertions(vec![ServiceStateAssertion::Started]);
    let ready = assertions(vec![ServiceStateAssertion::Started, ServiceStateAssertion::Ready]);
    let complete = assertions(vec![ServiceStateAssertion::Started, ServiceStateAssertion::Complete]);

    let waiting = refs.evaluate(ServiceRequirement::Up, &running);
    assert_eq!(waiting.decision, "wait");
    assert_eq!(waiting.lifecycle_kind, "dependency-wait");

    for satisfied in [&ready, &complete] {
        let admitted = refs.evaluate(ServiceRequirement::Up, satisfied);
        assert_eq!(admitted.decision, "pass");
        assert!(admitted.start_side_effect_admitted);
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_demand_without_evidence_waits_for_admission() {
    let refs = DemandRefs::new("");
    let ready = assertions(vec![ServiceStateAssertion::Ready]);
    let evaluation = evaluate_service_demand(&ServiceDemandEvaluationInput {
        service_id: "service:frontend",
        demand_ref: &refs.demand,
        manifest_ref: &refs.manifest,
        dependencies: &[ServiceDependencyInput {
            dependency_ref: &refs.dependency,
            requirement: ServiceRequirement::Ready,
            assertions: &ready,
        }],
        authority_refs: &[],
        resource_refs: &[],
        evidence_refs: &[],
    })
    .expect("admission wait");
    assert_eq!(evaluation.lifecycle_kind, "admission-wait");
    assert_eq!(evaluation.diagnostics, vec![
        "service start requires authority evidence".to_owned(),
        "service start requires resource evidence".to_owned(),
        "service start requires lifecycle evidence".to_owned(),
    ]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_lifecycle_assertions_are_dataspace_values() {
    let evidence_ref = content_ref_from_bytes(b"readiness-evidence");
    let assertion = service_lifecycle_assertion("service:frontend", ServiceAssertionKind::Ready, None, &[evidence_ref])
        .expect("service assertion");
    let mut state = molten_dataspace_core::dataspace::RuntimeState::new(1);
    state.apply_step(&molten_dataspace_core::journal::RuntimeStep::Assert {
        actor: "service:frontend".to_owned(),
        value: assertion.clone(),
    });
    assert_eq!(state.snapshot().assertions.len(), 1);
    let fields = assertion.as_packed().symbol_record_fields("lifecycle-service-assertion-v1", 6);
    assert_eq!(fields.map(<[_]>::len), Some(6));
    let error = service_lifecycle_assertion(" ", ServiceAssertionKind::Ready, None, &[]).expect_err("blank id");
    assert_eq!(error.to_string(), "service lifecycle assertion id must be non-empty");
    let error =
        service_lifecycle_assertion("s", ServiceAssertionKind::Stop, Some("nope"), &[]).expect_err("bad target");
    assert!(error.to_string().ends_with(", got nope"));
}

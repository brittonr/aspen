use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) const SERVICE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const DEPENDENCY_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const DEMANDER_REF: &str = "scope:demander-a";
pub(super) const OTHER_DEMANDER_REF: &str = "scope:demander-b";

pub(super) struct DemandSpec<'a> {
    pub(super) service_ref: &'a str,
    pub(super) kind: crate::dataspace::ServiceDemandKind,
    pub(super) demander_ref: &'a str,
}

pub(super) fn demand(spec: DemandSpec<'_>) -> crate::dataspace::ServiceDemandAssertion {
    crate::dataspace::ServiceDemandAssertion {
        service_ref: spec.service_ref.to_string(),
        kind: spec.kind,
        demander_ref: spec.demander_ref.to_string(),
        operation_identity: "operation:demand-a".to_string(),
    }
}

pub(super) fn demand_set(demands: &[crate::dataspace::ServiceDemandAssertion]) -> crate::dataspace::ServiceDemandSet {
    let assertions: Vec<crate::journal::RuntimeAssertion> = demands
        .iter()
        .map(|demand| crate::journal::RuntimeAssertion {
            actor: demand.demander_ref.clone(),
            value: demand.to_assertion_value(),
            facet: None,
        })
        .collect();
    crate::dataspace::ServiceDemandSet::derive(&assertions).expect("the demand set derives")
}

pub(super) fn dependency_state(demands: &crate::dataspace::ServiceDemandSet) -> RuntimeServiceDependenciesState {
    RuntimeServiceDependenciesState {
        service_ref: SERVICE_REF.to_string(),
        demanded_service_refs: Vec::new(),
        dependency_refs: vec![DEPENDENCY_REF.to_string()],
        ready_service_refs: Vec::new(),
        failed_service_refs: Vec::new(),
        force_run_refs: Vec::new(),
        restart_refs: Vec::new(),
        reverse_dependency_refs: Vec::new(),
        shutdown_refs: Vec::new(),
        live_demand_demanders: Vec::new(),
    }
    .with_demand_assertions(demands)
}

#[test]
fn dependency_gated_demand_waits_for_the_declared_dependencies() {
    // r[verify molten.runtime_spine.demand_assertion_lifetime]
    let demands = demand_set(&[demand(DemandSpec {
        service_ref: SERVICE_REF,
        kind: crate::dataspace::ServiceDemandKind::DependencyGated,
        demander_ref: DEMANDER_REF,
    })]);
    let waiting = dependency_state(&demands);
    assert_eq!(waiting.demanded_service_refs, vec![SERVICE_REF.to_string()]);
    assert!(waiting.force_run_refs.is_empty());
    let denied = evaluate_service_dependencies(&waiting);
    assert!(!denied.is_allowed, "diagnostics: {:?}", denied.receipt.diagnostics);
    assert!(
        denied.receipt.diagnostics.iter().any(|diagnostic| diagnostic == "service-dependencies-not-ready"),
        "diagnostics: {:?}",
        denied.receipt.diagnostics
    );

    let ready = RuntimeServiceDependenciesState {
        ready_service_refs: vec![DEPENDENCY_REF.to_string()],
        ..waiting
    };
    let admitted = evaluate_service_dependencies(&ready);
    assert!(admitted.is_allowed);
}

#[test]
fn force_run_demand_bypasses_the_ordering_by_declaration() {
    // r[verify molten.runtime_spine.demand_assertion_lifetime]
    let demands = demand_set(&[demand(DemandSpec {
        service_ref: SERVICE_REF,
        kind: crate::dataspace::ServiceDemandKind::ForceRun,
        demander_ref: DEMANDER_REF,
    })]);
    let state = dependency_state(&demands);
    assert_eq!(state.force_run_refs, vec![SERVICE_REF.to_string()]);
    let admitted = evaluate_service_dependencies(&state);
    assert!(admitted.is_allowed, "diagnostics: {:?}", admitted.receipt.diagnostics);
    assert!(
        admitted.receipt.checks.iter().any(|check| check == "demand-dependencies-ready"),
        "checks: {:?}",
        admitted.receipt.checks
    );
}

#[test]
fn withdrawing_the_only_demand_allows_shutdown_and_another_demander_prevents_it() {
    // r[verify molten.runtime_spine.demand_assertion_lifetime]
    let demanded = demand_set(&[demand(DemandSpec {
        service_ref: SERVICE_REF,
        kind: crate::dataspace::ServiceDemandKind::DependencyGated,
        demander_ref: DEMANDER_REF,
    })]);
    let shutdown = RuntimeServiceDependenciesState {
        shutdown_refs: vec![SERVICE_REF.to_string()],
        ..dependency_state(&demanded)
    };
    let denied = evaluate_service_dependencies(&shutdown);
    assert!(!denied.is_allowed);
    assert!(
        denied
            .receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "service-shutdown-with-live-demand")
    );

    let two_demanders = demand_set(&[
        demand(DemandSpec {
            service_ref: SERVICE_REF,
            kind: crate::dataspace::ServiceDemandKind::DependencyGated,
            demander_ref: DEMANDER_REF,
        }),
        demand(DemandSpec {
            service_ref: SERVICE_REF,
            kind: crate::dataspace::ServiceDemandKind::DependencyGated,
            demander_ref: OTHER_DEMANDER_REF,
        }),
    ]);
    let still_demanded = RuntimeServiceDependenciesState {
        shutdown_refs: vec![SERVICE_REF.to_string()],
        ..dependency_state(&two_demanders)
    };
    let denied = evaluate_service_dependencies(&still_demanded);
    assert!(!denied.is_allowed);

    let withdrawn = demand_set(&[]);
    let eligible = RuntimeServiceDependenciesState {
        shutdown_refs: vec![SERVICE_REF.to_string()],
        ..dependency_state(&withdrawn)
    };
    let admitted = evaluate_service_dependencies(&eligible);
    assert!(admitted.is_allowed);
}

#[test]
fn an_unverified_provider_never_satisfies_demand() {
    // r[verify molten.runtime_spine.demand_assertion_lifetime]
    let demands = demand_set(&[demand(DemandSpec {
        service_ref: SERVICE_REF,
        kind: crate::dataspace::ServiceDemandKind::DependencyGated,
        demander_ref: DEMANDER_REF,
    })]);
    let state = dependency_state(&demands);
    assert!(state.ready_service_refs.is_empty());
    let denied = evaluate_service_dependencies(&state);
    assert!(!denied.is_allowed);
    assert!(denied.receipt.diagnostics.iter().any(|diagnostic| diagnostic == "service-dependencies-not-ready"));
}

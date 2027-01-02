//! The service dependency predicate over demand-derived facts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::sets::*;
use crate::dataspace::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SERVICE_DEPENDENCIES_PREDICATE: &str = "molten.trellis-runtime.service-dependencies.v1";
const SERVICE_CHECKS: &[&str] = &[
    "service-refs-canonical",
    "demand-dependencies-ready",
    "failed-dependency-admission",
    "restart-refs-match-failures",
    "shutdown-reverse-dependencies-first",
    "shutdown-after-last-demand-withdrawal",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeServiceDependenciesState {
    pub service_ref: String,
    pub demanded_service_refs: Vec<String>,
    pub dependency_refs: Vec<String>,
    pub ready_service_refs: Vec<String>,
    pub failed_service_refs: Vec<String>,
    pub force_run_refs: Vec<String>,
    pub restart_refs: Vec<String>,
    pub reverse_dependency_refs: Vec<String>,
    pub shutdown_refs: Vec<String>,
    /// The demanding scopes that still demand this service. The demand assertions own the demand
    /// lifetime, and a shutdown is eligible only when the last live demand is withdrawn.
    pub live_demand_demanders: Vec<String>,
}

impl RuntimeServiceDependenciesState {
    /// The demand-derived predicate input.
    ///
    /// The demanded services and the force-run declarations come from the live demand
    /// assertions, so the predicate stays pure over derived facts and never reads ambient state.
    pub fn with_demand_assertions(mut self, demands: &ServiceDemandSet) -> Self {
        self.demanded_service_refs = demands.demanded_service_refs();
        self.force_run_refs = demands.force_run_service_refs();
        self.live_demand_demanders = demands.demanders_for(&self.service_ref);
        self
    }

    pub fn dependency_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-service-dependencies-state-v2", vec![
            ref_record(molten_preserves_core::view::FieldLabel("service-ref"), &self.service_ref),
            ref_list_value("demanded-service-refs", &self.demanded_service_refs),
            ref_list_value("dependency-refs", &self.dependency_refs),
            ref_list_value("ready-service-refs", &self.ready_service_refs),
            ref_list_value("failed-service-refs", &self.failed_service_refs),
            ref_list_value("force-run-refs", &self.force_run_refs),
            ref_list_value("restart-refs", &self.restart_refs),
            ref_list_value("reverse-dependency-refs", &self.reverse_dependency_refs),
            ref_list_value("shutdown-refs", &self.shutdown_refs),
            ref_list_value("live-demand-demanders", &self.live_demand_demanders),
        ])
    }
}

pub type ServiceDependenciesResult = RuntimePredicateResult;

pub fn evaluate_service_dependencies(state: &RuntimeServiceDependenciesState) -> ServiceDependenciesResult {
    let diagnostics = validate_service_dependencies(state);
    let dependency_ref = state.dependency_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-service-dependencies-input-v1",
        key_label: "dependency-ref",
        key: &dependency_ref,
        state: state.to_value(),
    });
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: SERVICE_DEPENDENCIES_PREDICATE,
        input_value,
        state_refs: canonical_state_refs(dependency_ref, [state.service_ref.as_str()]),
        checks: SERVICE_CHECKS,
        diagnostics,
    })
}

fn validate_service_refs(state: &RuntimeServiceDependenciesState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(32);
    diagnostics.extend(noncanonical_diagnostic(&state.service_ref, DiagnosticCode("service-ref-noncanonical")));
    let lists = [
        (&state.demanded_service_refs, "demanded"),
        (&state.dependency_refs, "dependency"),
        (&state.ready_service_refs, "ready"),
        (&state.failed_service_refs, "failed"),
        (&state.force_run_refs, "force-run"),
        (&state.restart_refs, "restart"),
        (&state.reverse_dependency_refs, "reverse-dependency"),
        (&state.shutdown_refs, "shutdown"),
    ];
    for (refs, field) in lists {
        diagnostics.extend(validate_sorted_content_refs(refs, molten_preserves_core::view::RecordField {
            record: "service",
            field,
        }));
    }
    if state.live_demand_demanders.iter().any(|demander| demander.trim().is_empty()) {
        diagnostics.push("service-live-demand-demander-empty".to_string());
    }
    debug_assert_eq!(lists.len(), 8);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

fn validate_service_dependencies(state: &RuntimeServiceDependenciesState) -> Vec<String> {
    let mut diagnostics = validate_service_refs(state);
    let service_ref = state.service_ref.as_str();
    let dependency_refs = string_set(&state.dependency_refs);
    let ready_refs = string_set(&state.ready_service_refs);
    let failed_refs = string_set(&state.failed_service_refs);
    let restart_refs = string_set(&state.restart_refs);
    let shutdown_refs = string_set(&state.shutdown_refs);
    if has_set_intersection(&ready_refs, &failed_refs) {
        diagnostics.push("service-ready-and-failed".to_string());
    }
    if !is_subset(&restart_refs, &failed_refs) {
        diagnostics.push("service-restart-without-failure".to_string());
    }
    let is_demanded = string_set(&state.demanded_service_refs).contains(service_ref);
    let is_force_run = string_set(&state.force_run_refs).contains(service_ref);
    let is_ready = ready_refs.contains(service_ref);
    if (is_demanded || is_ready) && !is_force_run && !is_subset(&dependency_refs, &ready_refs) {
        diagnostics.push("service-dependencies-not-ready".to_string());
    }
    let failed_dependencies = set_intersection(&dependency_refs, &failed_refs);
    if !failed_dependencies.is_empty() && !is_force_run && !is_subset(&failed_dependencies, &restart_refs) {
        diagnostics.push("service-failed-dependency-without-admission".to_string());
    }
    let is_shutting_down = shutdown_refs.contains(service_ref);
    if is_shutting_down && !is_subset(&string_set(&state.reverse_dependency_refs), &shutdown_refs) {
        diagnostics.push("service-shutdown-before-reverse-dependencies".to_string());
    }
    if is_shutting_down && !state.live_demand_demanders.is_empty() {
        diagnostics.push("service-shutdown-with-live-demand".to_string());
    }
    debug_assert!(failed_dependencies.len() <= dependency_refs.len());
    debug_assert!(ready_refs.len() <= state.ready_service_refs.len());
    normalized(diagnostics)
}

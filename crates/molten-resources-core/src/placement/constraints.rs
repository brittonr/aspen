//! Full placement evaluation: constraints and hard taints against explicit target properties.

use super::MAX_CONSTRAINTS;
use super::model::ConstraintKind;
use super::model::PlacementConstraint;
use super::model::PlacementDecision;
use super::model::PlacementRequest;
use super::model::Toleration;
use super::model::TolerationOperator;

/// Full placement evaluation including fit, constraints, and taint checks.
pub fn evaluate_placement(
    request: &PlacementRequest,
    explicit_target_properties: &[(String, String)],
) -> PlacementDecision {
    if request.constraints.len() > MAX_CONSTRAINTS {
        return denied(vec![format!(
            "constraint count {} exceeds maximum {MAX_CONSTRAINTS}",
            request.constraints.len()
        )]);
    }
    let mut diagnostics = Vec::with_capacity(request.constraints.len());
    for constraint in &request.constraints {
        let is_satisfied = constraint_is_satisfied(constraint, explicit_target_properties, &mut diagnostics);
        if !is_satisfied && constraint.kind == ConstraintKind::Required {
            return denied(diagnostics);
        }
    }
    if !hard_taints_tolerated(&request.tolerations, explicit_target_properties) {
        diagnostics.push("target has hard taints without matching tolerations".to_string());
        return denied(diagnostics);
    }
    PlacementDecision {
        decision: "pass".to_string(),
        target_ref: Some("target".to_string()),
        quota_consumed: None,
        diagnostics,
    }
}

fn denied(diagnostics: Vec<String>) -> PlacementDecision {
    PlacementDecision {
        decision: "deny".to_string(),
        target_ref: None,
        quota_consumed: None,
        diagnostics,
    }
}

/// Required and anti-affinity constraints need a matching target property; preferred
/// constraints never deny.
fn constraint_is_satisfied(
    constraint: &PlacementConstraint,
    explicit_target_properties: &[(String, String)],
    diagnostics: &mut Vec<String>,
) -> bool {
    if constraint.kind == ConstraintKind::Preferred {
        return true;
    }
    let is_found = explicit_target_properties
        .iter()
        .any(|(key, value)| key == &constraint.key && constraint.values.contains(value));
    if !is_found {
        diagnostics.push(format!(
            "required constraint not satisfied: {} {:?} {:?}",
            constraint.key, constraint.operator, constraint.values,
        ));
    }
    is_found
}

/// Hard taints come from the target's `taint.no-schedule` / `taint.no-execute` properties.
fn hard_taints_tolerated(tolerations: &[Toleration], explicit_target_properties: &[(String, String)]) -> bool {
    let taint_keys: Vec<&String> = explicit_target_properties
        .iter()
        .filter(|(key, _)| key == "taint.no-schedule" || key == "taint.no-execute")
        .map(|(_, value)| value)
        .collect();
    if taint_keys.is_empty() {
        return true;
    }
    tolerations.iter().any(|toleration| {
        taint_keys.iter().any(|taint_key| match toleration.operator {
            TolerationOperator::Equal => toleration.key == **taint_key,
            TolerationOperator::Exists => true,
        })
    })
}

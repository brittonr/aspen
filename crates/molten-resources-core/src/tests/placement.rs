//! Placement fit, constraints, and taint/toleration matching.

use super::support::amounts;
use super::support::capacity;
use super::support::placement_request;
use crate::error::ResourceError;
use crate::placement::ConstraintKind;
use crate::placement::ConstraintOperator;
use crate::placement::MAX_CONSTRAINTS;
use crate::placement::PlacementConstraint;
use crate::placement::Taint;
use crate::placement::TaintEffect;
use crate::placement::Toleration;
use crate::placement::TolerationOperator;
use crate::placement::evaluate_placement;
use crate::placement::evaluate_placement_fit;
use crate::placement::evaluate_taint_toleration_match;

fn taint(key: &str, effect: TaintEffect) -> Taint {
    Taint {
        key: key.to_string(),
        value: "production".to_string(),
        effect,
    }
}

#[test]
fn placement_fits_admitted_capacity() {
    let mut request = placement_request(amounts(100, 1024), Some(capacity(500, 4096)));
    request.limits = amounts(200, 2048);
    let decision = evaluate_placement_fit(&request).expect("placement fit");
    assert_eq!(decision.decision, "pass");
    assert_eq!(decision.quota_consumed, Some(amounts(400, 3072)));
}

#[test]
fn over_quota_placement_denies() {
    let decision =
        evaluate_placement_fit(&placement_request(amounts(1000, 10000), Some(capacity(100, 512)))).expect("fit");
    assert_eq!(decision.decision, "deny");
    assert_eq!(decision.quota_consumed, None);
}

#[test]
fn missing_capacity_evidence_defers() {
    let decision = evaluate_placement_fit(&placement_request(amounts(1, 1), None)).expect("fit");
    assert_eq!(decision.decision, "defer");
    assert_eq!(decision.diagnostics, ["missing capacity evidence"]);
}

#[test]
fn request_over_its_own_limit_is_refused() {
    let mut request = placement_request(amounts(10, 1), Some(capacity(100, 100)));
    request.limits = amounts(5, 1);
    assert_eq!(evaluate_placement_fit(&request), Err(ResourceError::RequestExceedsLimit { resource: "cpu" }));
    request.limits = amounts(10, 0);
    assert_eq!(evaluate_placement_fit(&request), Err(ResourceError::RequestExceedsLimit { resource: "memory" }));
}

#[test]
fn tainted_target_without_toleration_denied() {
    let request = placement_request(amounts(100, 512), None);
    let props = vec![("taint.no-schedule".to_string(), "production".to_string())];
    assert_eq!(evaluate_placement(&request, &props).decision, "deny");
}

#[test]
fn tainted_target_with_matching_toleration_passes() {
    let mut request = placement_request(amounts(100, 512), None);
    request.tolerations = vec![Toleration {
        key: "production".to_string(),
        operator: TolerationOperator::Equal,
        value: None,
        effect: None,
    }];
    let props = vec![("taint.no-execute".to_string(), "production".to_string())];
    assert_eq!(evaluate_placement(&request, &props).decision, "pass");
}

#[test]
fn untolerated_taints_report_their_effects() {
    let taints = [
        taint("gpu", TaintEffect::NoSchedule),
        taint("zone", TaintEffect::NoExecute),
    ];
    let tolerations = [Toleration {
        key: "gpu".to_string(),
        operator: TolerationOperator::Equal,
        value: Some("production".to_string()),
        effect: Some(TaintEffect::NoSchedule),
    }];
    let untolerated = evaluate_taint_toleration_match(&taints, &tolerations).expect("match");
    assert_eq!(untolerated, [TaintEffect::NoExecute]);
    let wrong_value = [Toleration {
        value: Some("staging".to_string()),
        ..tolerations[0].clone()
    }];
    let untolerated = evaluate_taint_toleration_match(&taints, &wrong_value).expect("match");
    assert_eq!(untolerated, [TaintEffect::NoSchedule, TaintEffect::NoExecute]);
}

#[test]
fn resource_lifecycle_preflights_placement_constraints() {
    let preferred = PlacementConstraint {
        kind: ConstraintKind::Preferred,
        key: "zone".to_string(),
        operator: ConstraintOperator::In,
        values: vec!["east".to_string()],
    };
    let mut request = placement_request(amounts(1, 1), None);
    request.constraints = vec![preferred.clone(); MAX_CONSTRAINTS];
    let exact = evaluate_placement(&request, &[]);
    assert_eq!(exact.decision, "pass");
    assert_eq!(exact.target_ref.as_deref(), Some("target"));
    assert!(exact.diagnostics.is_empty());

    request.constraints[0].kind = ConstraintKind::Required;
    let admitted_invalid = evaluate_placement(&request, &[]);
    assert_eq!(admitted_invalid.decision, "deny");
    assert_eq!(admitted_invalid.diagnostics, [r#"required constraint not satisfied: zone In ["east"]"#]);

    request.constraints.push(preferred);
    let excess = evaluate_placement(&request, &[]);
    assert_eq!(excess.decision, "deny");
    assert_eq!(excess.target_ref, None);
    assert_eq!(excess.diagnostics, ["constraint count 65 exceeds maximum 64"]);
}

//! Declarative resource records: identity, metadata, status conditions, and deletion gates.

use super::*;

fn ready_condition(observed_generation: u64, evidence_refs: Vec<String>) -> StatusCondition {
    StatusCondition {
        observed_generation,
        condition_type: "Ready".to_string(),
        status: ConditionStatus::True,
        reason: "ServiceStarted".to_string(),
        severity: ConditionSeverity::Info,
        message: "Service is ready".to_string(),
        evidence_refs,
        observed_state_ref: None,
    }
}

fn owner(label: &str) -> OwnerRef {
    OwnerRef {
        resource_ref: ref_for(label),
        resource_type: "molten.test.parent.v1".to_string(),
        block_delete_on_deletion: true,
    }
}

fn identity(scope_ref: String, scoped_name: &str) -> ResourceIdentity {
    ResourceIdentity {
        resource_type: "molten.test.service.v1".to_string(),
        scope_ref,
        scoped_name: scoped_name.to_string(),
    }
}

#[test]
fn valid_resource_identity_produces_stable_ref() {
    let valid = identity(ref_for("scope"), "my-service");
    valid.validate().expect("valid identity");
    assert_eq!(valid.canonical_ref(), valid.canonical_ref(), "same identity produces same ref during replay");
    assert_ne!(valid.canonical_ref(), identity(ref_for("scope"), "other-service").canonical_ref());
}

#[test]
fn invalid_resource_identities_deny() {
    let mut empty_type = identity(ref_for("scope"), "my-service");
    empty_type.resource_type.clear();
    assert_eq!(empty_type.validate(), Err(ResourceError::Field(FieldError::Empty { field: "resource type" })));
    let bad_scope = identity("not-a-content-ref".to_string(), "my-service");
    assert!(matches!(
        bad_scope.validate(),
        Err(ResourceError::Field(FieldError::ContentRef { field: "scope ref", .. }))
    ));
    assert!(identity(ref_for("scope"), "UPPERCASE-INVALID").validate().is_err());
}

#[test]
fn valid_resource_record_with_metadata() {
    let mut record = sample_record();
    record.metadata.labels.insert("app".to_string(), "my-app".to_string());
    record.metadata.labels.insert("env".to_string(), "prod".to_string());
    let validated = validate_resource_record(&record).expect("valid resource record");
    assert_eq!(validated, record);
}

#[test]
fn valid_resource_record_with_observed_state() {
    let mut record = sample_record();
    record.observed_ref = Some(ref_for("observed"));
    validate_resource_record(&record).expect("resource with observed state");
}

#[test]
fn generation_zero_denies() {
    let mut record = sample_record();
    record.generation = 0;
    assert_eq!(validate_resource_record(&record), Err(ResourceError::Denied(Denial::ZeroGeneration)));
}

#[test]
fn non_canonical_desired_ref_denies() {
    let mut record = sample_record();
    record.desired_ref = "blake3:NOT-HEX".to_string();
    let error = validate_resource_record(&record).expect_err("desired ref must be canonical");
    assert!(matches!(
        error,
        ResourceError::Field(FieldError::ContentRef {
            field: "desired ref",
            ..
        })
    ));
}

#[test]
fn scoped_name_admits_lowercase_and_denies_uppercase() {
    validate_scoped_name("my-service.v1").expect("lowercase scoped name");
    assert!(matches!(
        validate_scoped_name("UPPERCASE-INVALID"),
        Err(ResourceError::Field(FieldError::InvalidCharacters {
            subject: "scoped name",
            ..
        }))
    ));
    assert_eq!(validate_scoped_name(" "), Err(ResourceError::Field(FieldError::Empty { field: "scoped name" })));
}

#[test]
fn invalid_label_key_denies() {
    let mut metadata = empty_metadata();
    metadata.labels.insert("invalid label key with spaces".to_string(), "value".to_string());
    assert!(validate_metadata(&metadata).is_err());
}

#[test]
fn invalid_label_value_denies() {
    let mut metadata = empty_metadata();
    metadata.labels.insert("valid-key".to_string(), "value with spaces".to_string());
    assert!(validate_metadata(&metadata).is_err());
}

#[test]
fn label_count_is_bounded_at_the_maximum() {
    let mut metadata = empty_metadata();
    metadata.labels = (0..MAX_LABEL_COUNT).map(|i| (format!("key-{i}"), "value".to_string())).collect();
    validate_metadata(&metadata).expect("exactly bounded labels");
    metadata.labels.insert("one-over".to_string(), "value".to_string());
    assert_eq!(
        validate_metadata(&metadata),
        Err(ResourceError::Bound(molten_preserves_core::bounded::BoundError::CountExceeded {
            label: "label".to_string(),
            count: 257,
            maximum: 256,
        }))
    );
}

#[test]
fn valid_status_condition_passes_validation() {
    validate_status_condition(&ready_condition(1, vec![ref_for("evidence")]), 1).expect("valid status condition");
}

#[test]
fn stale_observed_generation_denies() {
    let error = validate_status_condition(&ready_condition(3, vec![ref_for("evidence")]), 2)
        .expect_err("stale observed generation should deny");
    assert!(error.to_string().contains("observed generation"), "error: {error}");
}

#[test]
fn missing_evidence_refs_denies_status_condition() {
    assert_eq!(
        validate_status_condition(&ready_condition(1, Vec::new()), 1),
        Err(ResourceError::Denied(Denial::MissingConditionEvidence))
    );
}

#[test]
fn deletion_ready_when_all_blockers_cleared() {
    let mut input = clear_gate();
    input.finalizers = vec!["controller-cleanup".to_string()];
    input.finalizer_cleanup_receipts = vec!["controller-cleanup-receipt".to_string()];
    let decision = evaluate_deletion_gate(&input).expect("deletion gate");
    assert_eq!(decision.decision, "deletion-ready");
    assert!(decision.unresolved_blockers.is_empty());
}

#[test]
fn missing_finalizer_cleanup_blocks_deletion() {
    let mut input = clear_gate();
    input.finalizers = vec!["controller-cleanup".to_string()];
    let decision = evaluate_deletion_gate(&input).expect("deletion evaluation");
    assert_eq!(decision.decision, "blocked");
    assert!(decision.unresolved_blockers.iter().any(|d| d.contains("controller-cleanup")));
}

#[test]
fn missing_deletion_authority_blocks_deletion() {
    let mut input = clear_gate();
    input.deletion_authority_refs.clear();
    let decision = evaluate_deletion_gate(&input).expect("deletion evaluation");
    assert_eq!(decision.decision, "blocked");
    assert!(decision.unresolved_blockers.iter().any(|d| d.contains("deletion authority")));
}

#[test]
fn active_pin_blocks_deletion() {
    let mut input = clear_gate();
    input.pin_refs = vec![ref_for("pin")];
    let decision = evaluate_deletion_gate(&input).expect("deletion evaluation");
    assert_eq!(decision.decision, "blocked");
    assert!(decision.unresolved_blockers.iter().any(|d| d.contains("pin")));
}

#[test]
fn live_owner_blocks_deletion() {
    let mut input = clear_gate();
    let parent = owner("owner");
    input.live_owner_refs = vec![parent.resource_ref.clone()];
    input.owner_refs = vec![parent];
    let decision = evaluate_deletion_gate(&input).expect("deletion evaluation");
    assert_eq!(decision.decision, "blocked");
    assert!(decision.unresolved_blockers.iter().any(|d| d.contains("live owner")));
}

// r[verify molten.lifecycle.gc_cleanup_gates.bounded_facts]
#[test]
fn deletion_gate_enforces_fact_bounds_before_deciding_cleanup() {
    let mut input = clear_gate();
    input.pin_refs = (0..MAX_EVIDENCE_REFS).map(|index| ref_for(&format!("pin-{index}"))).collect();
    let blocked = evaluate_deletion_gate(&input).expect("exactly bounded pins must be evaluated");
    assert_eq!(blocked.decision, "blocked");
    assert_eq!(blocked.unresolved_blockers.len(), MAX_EVIDENCE_REFS);
    input.pin_refs.push(ref_for("one-pin-over-bound"));
    assert!(evaluate_deletion_gate(&input).is_err(), "overbound pins cannot produce a deletion decision");

    input.pin_refs.clear();
    input.finalizers.push("x".repeat(MAX_DELETION_FACT_BYTES));
    input.finalizer_cleanup_receipts.push("x".repeat(MAX_DELETION_FACT_BYTES));
    let ready = evaluate_deletion_gate(&input).expect("exactly bounded finalizer fact must be evaluated");
    assert_eq!(ready.decision, "deletion-ready");
    assert!(ready.unresolved_blockers.is_empty());
    input.finalizers[0].push('x');
    assert_eq!(
        evaluate_deletion_gate(&input),
        Err(ResourceError::Denied(Denial::DeletionFactTooLarge { maximum: 4096 }))
    );
}

// r[verify molten.lifecycle.gc_cleanup_gates.bounded_facts]
#[test]
fn deletion_gate_limits_owner_refs_even_without_live_owners() {
    let mut input = clear_gate();
    input.owner_refs = (0..MAX_OWNER_REFS).map(|index| owner(&format!("owner-{index}"))).collect();
    assert_eq!(evaluate_deletion_gate(&input).expect("exact owner bound").decision, "deletion-ready");
    input.live_owner_refs.push(input.owner_refs[0].resource_ref.clone());
    assert_eq!(evaluate_deletion_gate(&input).expect("live owner").decision, "blocked");
    input.owner_refs.push(input.owner_refs[0].clone());
    assert!(evaluate_deletion_gate(&input).is_err(), "overbound owners cannot produce a deletion decision");
}

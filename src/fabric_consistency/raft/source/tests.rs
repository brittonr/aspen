pub(crate) mod fixtures;
mod root;

use fixtures::*;

fn verify(files: super::AdmissionFiles) -> crate::error::Result<super::VerifiedAdmission> {
    super::VerifiedAdmission::verify(files, &operator())
}

fn pin_at(files: super::AdmissionFiles, evaluated_at: u64) -> crate::error::Result<super::PinnedProductionAdmission> {
    super::PinnedProductionAdmission::pin(verify(files)?, evaluated_at)
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn compiled_operator_pin_is_the_one_ed25519_key_in_operators_ncl() {
    let pinned = super::pinned_approval_operator().expect("compiled operator pin");
    assert_eq!(pinned.operator_id, "aspen-production-approval-operator");
    assert_ne!(pinned.public_key, signing_key().verifying_key());
    let key = "public_key_hex = \"f5192f9b9571c62b35d23c80940b44dc750737165068d62b7c3aedad6490a6c5\",";
    let source = format!("operator_id = \"a\",\n{key}\n");
    assert!(super::approval_operator_from_ncl(&source).is_ok());
    assert!(super::approval_operator_from_ncl(&format!("{source}{key}\n")).is_err());
    assert!(super::approval_operator_from_ncl("operator_id = \"a\",\npublic_key_hex = \"f519\",\n").is_err());
    assert!(super::approval_operator_from_ncl(&source.replace("f519", "F519")).is_err());
    assert!(super::approval_operator_from_ncl(key).is_err());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn signed_approval_verifies_only_under_the_pinned_operator_key() {
    let approval = super::verify_signed_approval(&files().approval, &operator()).expect("operator-signed approval");
    assert_eq!(approval.environment, ENVIRONMENT);

    let wrong_key = signed(&approval_bytes(&matching_approval()), &other_signing_key());
    assert!(super::verify_signed_approval(&wrong_key, &operator()).is_err());
    let compiled = super::pinned_approval_operator().expect("compiled operator pin");
    assert!(super::verify_signed_approval(&files().approval, &compiled).is_err());
    let mut other_operator = files().approval;
    other_operator.operator_id = "another-operator".into();
    assert!(super::verify_signed_approval(&other_operator, &operator()).is_err());
    let mut unsigned_operator = matching_approval();
    unsigned_operator.operator = "another-operator".into();
    let renamed = signed(&approval_bytes(&unsigned_operator), &signing_key());
    assert!(super::verify_signed_approval(&renamed, &operator()).is_err());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn tampered_approval_bytes_or_signature_are_refused() {
    let envelope = files().approval;
    let mut bytes = hex::decode(&envelope.approval_hex).expect("hex");
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    let mut tampered = envelope.clone();
    tampered.approval_hex = hex::encode(&bytes);
    assert!(super::verify_signed_approval(&tampered, &operator()).is_err());
    let mut forged = envelope.clone();
    forged.signature_hex.replace_range(
        0..2,
        if forged.signature_hex.starts_with("00") {
            "01"
        } else {
            "00"
        },
    );
    assert!(super::verify_signed_approval(&forged, &operator()).is_err());
    let mut schema = envelope;
    schema.schema = "molten.consensus.operator-approval.v1".into();
    assert!(super::verify_signed_approval(&schema, &operator()).is_err());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn declared_environment_decides_inside_its_approval_window() {
    let pinned = pin_at(files(), APPROVED_AT + 1).expect("admitted inside the window");
    assert!(pinned.decision().is_admitted());
    assert_eq!(pinned.decision().environment, ENVIRONMENT);
    assert_ne!(pinned.decision().environment, molten_coordination_core::registry::CONSENSUS_ENVIRONMENT_PRODUCTION);
    assert!(pin_at(files(), APPROVED_AT).is_ok());
    assert!(pin_at(files(), EXPIRES_AT - 1).is_ok());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn expired_not_yet_valid_or_overlong_approvals_do_not_pin() {
    assert!(pin_at(files(), EXPIRES_AT).is_err());
    assert!(pin_at(files(), EXPIRES_AT + WINDOW).is_err());
    assert!(pin_at(files(), APPROVED_AT - 1).is_err());
    let mut overlong = matching_approval();
    overlong.expires_at = APPROVED_AT + WINDOW + 1;
    assert!(pin_at(files_with(&overlong), APPROVED_AT + 1).is_err());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn approvals_bound_to_another_policy_environment_or_evidence_do_not_pin() {
    let mut wrong_policy = matching_approval();
    wrong_policy.policy_ref = crate::preserves_rail::content_ref_from_bytes(b"another-policy");
    assert!(verify(files_with(&wrong_policy)).is_ok(), "a signed approval for another policy still parses");
    assert!(pin_at(files_with(&wrong_policy), APPROVED_AT + 1).is_err());
    let mut wrong_descriptor = matching_approval();
    wrong_descriptor.descriptor_ref = crate::preserves_rail::content_ref_from_bytes(b"another-descriptor");
    assert!(pin_at(files_with(&wrong_descriptor), APPROVED_AT + 1).is_err());
    let mut fewer_refs = matching_approval();
    fewer_refs.evidence_refs.pop();
    assert!(pin_at(files_with(&fewer_refs), APPROVED_AT + 1).is_err());
    let mut other_environment = matching_approval();
    other_environment.environment = "another-lan".into();
    assert!(verify(files_with(&other_environment)).is_err());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn declaration_must_hash_to_the_policy_failure_model_and_scope_the_selection() {
    let mut edited = files();
    edited.declaration["out_of_model"] = serde_json::json!(["wan", "wifi"]);
    assert!(verify(edited).is_err());
    let mut reordered = files();
    reordered.declaration = serde_json::from_str(&serde_json::to_string_pretty(&declaration()).expect("json"))
        .expect("reparsed declaration");
    assert!(verify(reordered).is_ok(), "the ref is over canonical JSON, not its layout");
    let mut fractional = files();
    fractional.declaration["voters"] = serde_json::json!(3.0);
    assert!(verify(fractional).is_err());
    let mut reselected = files();
    reselected.environment = "another-lan".into();
    assert!(verify(reselected).is_err());
    let mut policy = files();
    policy.policy_hex.push_str("00");
    assert!(verify(policy).is_err());
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn pinned_receipt_reverifies_and_is_the_only_admission_consumers_accept() {
    let pinned = pinned();
    let receipt = pinned.decision().receipt_ref.clone();
    assert!(pinned.admits(true, &receipt).expect("pinned claim"));
    assert!(pinned.admits(true, &receipt).expect("the same claim again"), "the ref is stable once pinned");
    assert!(!pinned.admits(false, &receipt).expect("unclaimed admission"));
    let substituted = crate::preserves_rail::content_ref_from_bytes(b"substituted-production-decision");
    assert!(!pinned.admits(true, &substituted).expect("rebound claim"));
    let later = pin_at(files(), APPROVED_AT + 2).expect("a later decision");
    assert_ne!(later.decision().receipt_ref, receipt, "each evaluation time yields its own receipt");
    assert!(!later.admits(true, &receipt).expect("another start's receipt"));

    let denial = crate::fabric_consistency::raft::production_admission_decision().expect("denial").receipt_ref;
    assert!(crate::fabric_consistency::raft::is_production_accepted(false, &denial, Some(&pinned)).expect("denial"));
    assert!(crate::fabric_consistency::raft::is_production_accepted(true, &receipt, Some(&pinned)).expect("pinned"));
    assert!(!crate::fabric_consistency::raft::is_production_accepted(true, &receipt, None).expect("unpinned"));
    assert!(!crate::fabric_consistency::raft::is_production_denial(true, &receipt).expect("collaboration"));
    assert!(!crate::fabric_consistency::raft::is_production_denial(false, &receipt).expect("collaboration"));
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn approval_window_bounds_the_pinned_admission() {
    let pinned = pinned();
    assert_eq!(pinned.expires_at(), EXPIRES_AT);
    assert!(pinned.is_current(APPROVED_AT));
    assert!(pinned.is_current(EXPIRES_AT - 1));
    assert!(!pinned.is_current(EXPIRES_AT));
    assert!(!pinned.is_current(APPROVED_AT - 1));
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn policy_export_lowers_only_the_named_environment_policy() {
    let declaration = super::parse_declaration(&declaration()).expect("declaration");
    let registration = registration(&declaration.declaration_ref);
    let exported = super::production_policy_value(&registration, ENVIRONMENT).expect("exported policy");
    assert_eq!(molten_preserves_core::writer::encode_canonical(&exported), policy_bytes());
    assert!(super::production_policy_value(&registration, "another-lan").is_err());
    let mut duplicated = registration.clone();
    let policy = duplicated["environment_policies"][0].clone();
    duplicated["environment_policies"].as_array_mut().expect("policies").push(policy);
    assert!(super::production_policy_value(&duplicated, ENVIRONMENT).is_err());
    let mut partial = registration;
    partial["environment_policies"][0]["evidence"] = serde_json::json!({});
    assert!(
        super::production_policy_value(&partial, ENVIRONMENT).is_ok(),
        "the parser admits; the decision denies"
    );
}

pub(crate) mod fixtures;
mod root;

use fixtures::*;

fn verify(files: super::AdmissionFiles) -> crate::failures::Result<super::VerifiedAdmission> {
    super::VerifiedAdmission::verify(files)
}

fn pin_on(
    files: super::AdmissionFiles,
    source_binding_ref: &str,
) -> crate::failures::Result<super::PinnedProductionAdmission> {
    super::PinnedProductionAdmission::pin(verify(files)?, source_binding_ref)
}

fn policy_files(registration: &serde_json::Value) -> super::AdmissionFiles {
    let policy = super::production_policy_value(registration, ENVIRONMENT).expect("exported policy");
    super::AdmissionFiles {
        policy_hex: hex::encode(molten_preserves_core::writer::encode_canonical(&policy)),
        ..files()
    }
}

fn declaration_ref() -> String {
    super::parse_declaration(&declaration()).expect("declaration").declaration_ref
}

// r[verify molten.fabric_consistency.production_admission_decision]
// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn a_declared_environment_admits_only_on_the_binding_its_policy_names() {
    let pinned = pin_on(files(), &startup_binding()).expect("admitted on the evidenced binding");
    assert!(pinned.decision().is_admitted());
    assert_eq!(pinned.decision().environment, ENVIRONMENT);
    assert_eq!(pinned.decision().source_binding_ref.as_deref(), Some(startup_binding().as_str()));
    assert_ne!(pinned.decision().environment, molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_PRODUCTION);

    let upgraded = upgraded_startup_binding();
    let error = pin_on(files(), &upgraded).expect_err("an upgraded runtime is not admitted");
    let expected = format!("admits startup source binding {}, not this node's {upgraded}", startup_binding());
    assert!(error.to_string().contains(&expected), "{error}");
    let denial = verify(files()).expect("verified").decide(&upgraded).expect("decision");
    assert!(!denial.is_admitted());
    assert_eq!(denial.diagnostics.len(), 1, "{:?}", denial.diagnostics);
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn policies_for_another_environment_or_without_full_evidence_do_not_pin() {
    let mut partial = registration(&declaration_ref());
    partial["environment_policies"][0]["evidence"]
        .as_object_mut()
        .expect("evidence")
        .remove("operator-recovery");
    assert!(verify(policy_files(&partial)).is_ok(), "the parser admits; the decision denies");
    let error = pin_on(policy_files(&partial), &startup_binding()).expect_err("partial evidence");
    assert!(error.to_string().contains("binds no accepted operator-recovery evidence"), "{error}");
    let mut reselected = files();
    reselected.environment = "another-lan".into();
    assert!(verify(reselected).is_err());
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
    let mut policy = files();
    policy.policy_hex.push_str("00");
    assert!(verify(policy).is_err());
}

// r[verify molten.fabric_consistency.production_evidence_keys]
#[test]
fn a_declaration_names_distinct_member_probe_keys_and_the_controller_client_key() {
    let parsed = super::parse_declaration(&declaration()).expect("declaration");
    assert_eq!(parsed.hosts[1].probe_public_key, public_key(Some(1)));
    assert_eq!(parsed.hosts[1].endpoint(), "192.0.2.11:7500");
    assert_eq!(parsed.topology.controller_client_public_key, public_key(None));
    let cases: [fn(&mut serde_json::Value); 5] = [
        |declaration| drop(declaration["hosts"][0].as_object_mut().map(|host| host.remove("probe_public_key"))),
        |declaration| drop(declaration.as_object_mut().map(|fields| fields.remove("topology"))),
        |declaration| declaration["hosts"][1]["probe_public_key"] = public_key(Some(0)).into(),
        |declaration| declaration["topology"]["controller_client_public_key"] = public_key(Some(2)).into(),
        |declaration| declaration["hosts"][2]["probe_public_key"] = public_key(Some(2)).to_uppercase().into(),
    ];
    for (index, edit) in cases.into_iter().enumerate() {
        let mut edited = declaration();
        edit(&mut edited);
        assert!(super::parse_declaration(&edited).is_err(), "case {index}");
    }
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn pinned_receipt_reverifies_and_is_the_only_admission_consumers_accept() {
    let pinned = pinned();
    let receipt = pinned.decision().receipt_ref.clone();
    let admitted = crate::fabric_consistency::raft::ProductionClaim::Admitted;
    let denied = crate::fabric_consistency::raft::ProductionClaim::Denied;
    assert!(pinned.admits(admitted, &receipt).expect("pinned claim"));
    assert!(pinned.admits(admitted, &receipt).expect("the same claim again"), "the ref is stable once pinned");
    assert!(!pinned.admits(denied, &receipt).expect("unclaimed admission"));
    let substituted = crate::codec::content_ref_from_bytes(b"substituted-production-decision");
    assert!(!pinned.admits(admitted, &substituted).expect("rebound claim"));
    let upgraded = upgraded_startup_binding();
    let rebound = pin_on(
        policy_files(&registration_for(RegistrationRefs {
            failure_model_ref: &declaration_ref(),
            source_binding_ref: &upgraded,
        })),
        &upgraded,
    )
    .expect("a policy re-authored for the upgraded runtime");
    assert_ne!(rebound.decision().receipt_ref, receipt, "each runtime's admission is its own receipt");
    assert!(!rebound.admits(admitted, &receipt).expect("the older runtime's receipt"));

    let denial = crate::fabric_consistency::raft::production_admission_decision().expect("denial").receipt_ref;
    assert!(crate::fabric_consistency::raft::is_production_accepted(denied, &denial, Some(&pinned)).expect("denial"));
    assert!(
        crate::fabric_consistency::raft::is_production_accepted(admitted, &receipt, Some(&pinned)).expect("pinned")
    );
    assert!(!crate::fabric_consistency::raft::is_production_accepted(admitted, &receipt, None).expect("unpinned"));
    assert!(!crate::fabric_consistency::raft::is_production_denial(admitted, &receipt).expect("collaboration"));
    assert!(!crate::fabric_consistency::raft::is_production_denial(denied, &receipt).expect("collaboration"));
}

// r[verify molten.fabric_consistency.production_admission_decision]
// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn policy_export_lowers_only_the_named_environment_policy_with_its_binding() {
    let registration = registration(&declaration_ref());
    let exported = super::production_policy_value(&registration, ENVIRONMENT).expect("exported policy");
    assert_eq!(molten_preserves_core::writer::encode_canonical(&exported), policy_bytes());
    assert!(super::production_policy_value(&registration, "another-lan").is_err());
    let mut duplicated = registration.clone();
    let policy = duplicated["environment_policies"][0].clone();
    duplicated["environment_policies"].as_array_mut().expect("policies").push(policy);
    assert!(super::production_policy_value(&duplicated, ENVIRONMENT).is_err());

    let mut unbound = registration.clone();
    unbound["environment_policies"][0].as_object_mut().expect("policy").remove("source_binding_ref");
    let error = super::production_policy_value(&unbound, ENVIRONMENT).expect_err("a policy without a binding");
    assert!(error.to_string().contains("source_binding_ref"), "{error}");
    let malformed = registration_for(RegistrationRefs {
        failure_model_ref: &declaration_ref(),
        source_binding_ref: "binding.json",
    });
    assert!(super::production_policy_value(&malformed, ENVIRONMENT).is_err());
    let mut windowed = registration;
    windowed["environment_policies"][0]["approval_window_seconds"] = serde_json::json!(2_592_000);
    assert!(super::production_policy_value(&windowed, ENVIRONMENT).is_err(), "the approval window is gone");
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn reserved_scopes_are_refused_by_the_loader_and_the_export() {
    for reserved in ["production", "model", ""] {
        let mut selected = files();
        selected.environment = reserved.into();
        selected.declaration["environment"] = reserved.into();
        let error = verify(selected).expect_err("a reserved selection");
        assert!(error.to_string().contains("reserved scope"), "{reserved:?}: {error}");
        let mut registration = registration(&declaration_ref());
        registration["environment_policies"][0]["environment"] = reserved.into();
        let error = super::production_policy_value(&registration, reserved).expect_err("a reserved export");
        assert!(error.to_string().contains("reserved scope"), "{reserved:?}: {error}");
    }
}

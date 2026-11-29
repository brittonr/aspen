// r[verify molten.testing.chaoscontrol_smr_evidence]
// r[verify molten.testing.chaoscontrol_smr_validation]

#[path = "derived.rs"]
mod derived;
#[path = "fixture.rs"]
mod fixture;
#[path = "forge.rs"]
mod forge;
#[path = "negative.rs"]
mod negative;

use preserves::ValueImpl as _;

#[test]
fn real_signed_campaign_bundle_imports_as_bounded_guest_evidence() {
    let inputs = fixture::real_inputs();
    let imported = super::import(&inputs).expect("real z1-process-restart bundle");
    assert_eq!(imported.status, "guest-execution-pass");
    assert_eq!(imported.verdict, chaoscontrol_smr::SafetyVerdict::Pass);
    assert_eq!(imported.replay_class, "not-replayed");
    assert_eq!(imported.execution_ref, fixture::EXECUTION_REF);
    assert_eq!(imported.receipt_ref, fixture::RECEIPT_REF);
    assert_eq!(imported.receipt_ref, crate::preserves_rail::canonical_hash(&imported.value).unwrap());
}

// r[verify molten.testing.chaoscontrol_smr_boundary]
#[test]
fn receipt_retains_inputs_and_readback_reproduces_the_same_receipt() {
    let inputs = fixture::real_inputs();
    let imported = super::import(&inputs).unwrap();
    let retained = super::retained_inputs(&imported.value).unwrap();
    assert_eq!(retained, inputs);
    assert_eq!(super::import(&retained).unwrap().receipt_ref, imported.receipt_ref);
}

// r[verify molten.testing.chaoscontrol_smr_claim_boundary]
#[test]
fn receipt_states_no_authority_and_every_molten_non_claim() {
    let imported = super::import(&fixture::real_inputs()).unwrap();
    let fields = imported.value.collect_simple_record(super::GUEST_RECEIPT_RECORD_LABEL, Some(2)).unwrap();
    let summary: &preserves::IOValue = (&fields[0]).into();
    let text = crate::preserves_rail::to_text(summary).unwrap();
    assert!(text.contains("<entry \"authority\" #f>"));
    assert!(text.contains("<entry \"evidence_class\" \"guest-execution\">"));
    for claim in super::GUEST_RECEIPT_NON_CLAIMS {
        assert!(text.contains(&format!("\"{claim}\"")), "missing non-claim {claim}");
    }
}

#[test]
fn coherent_forger_reproduces_an_importable_bundle() {
    let forge = forge::Forger::new();
    let imported = forge.import().expect("re-keyed fixture");
    assert_eq!(imported.status, "guest-execution-pass");
}

#[test]
fn interpreted_locations_name_only_bundle_relative_members() {
    let located = super::interpreted_locations(&fixture::real_inputs().bundle).unwrap();
    let roles: Vec<&str> = located.iter().map(|(role, _)| role.as_str()).collect();
    assert_eq!(roles, super::INTERPRETED_ROLES);
    assert!(located.iter().all(|(_, location)| location.starts_with("run/")));
    let mut forge = forge::Forger::new();
    forge.bundle(|bundle| bundle.artifacts.iter_mut().find(|a| a.role == "drains").unwrap().location = "../x".into());
    assert_eq!(super::interpreted_locations(&forge.inputs.bundle).unwrap_err(), super::ImportIssue::Artifact);
}

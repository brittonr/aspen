//! Planted Raft static<->dynamic, self-supplied key, run-kind, and reboot-for-disk-loss
//! negative controls (Controls 1, 2, 5, 6, 7).

use super::fixtures::binding_ref;
use super::fixtures::multi_host_declaration;
use super::fixtures::reader_for;
use super::fixtures::ref_of;
use super::fixtures::rogue_key;
use super::run_fixtures::build_dynamic_run;
use super::run_fixtures::build_family_artifact;
use crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle;
use crate::testbed::dynamic_evidence::bundle::verify_dynamic_bundle_json;
use crate::testbed::dynamic_evidence::classes::DynamicRunKind;
use crate::testbed::dynamic_evidence::content::DISK_LOSS_FILE;
use crate::testbed::dynamic_evidence::content::SELECTION_FILE;
use crate::testbed::dynamic_evidence::content::SUMMARY_FILE;
use crate::testbed::dynamic_evidence::declaration::parse_dynamic_declaration;
use crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId;
use crate::testbed::dynamic_evidence::issue::DynamicIssue;
use crate::testbed::dynamic_evidence::producers::verify_family_evidence;

// Control (1): Valid live-raft-dynamic-v1 bundle offered to preserved static verifier -> DENIED.
// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn control_01_dynamic_bundle_offered_to_static_verifier_is_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    let (input, files) = build_dynamic_run(
        &decl,
        "dynamic-reconfiguration-3-4-3",
        "run-dyn-1",
        DynamicRunKind::DynamicReconfiguration343,
        &binding,
    );
    let mut rdr = reader_for(&files);
    let dynamic_bundle = assemble_dynamic_bundle(&input, &decl, &mut rdr).expect("valid dynamic bundle").bundle;

    let dynamic_json = serde_json::to_value(&dynamic_bundle).expect("dynamic json");
    assert!(serde_json::from_value::<crate::live_reliability::campaign::bundle::Digested>(dynamic_json).is_err());

    let projected_static = crate::live_reliability::campaign::bundle::Digested {
        schema: dynamic_bundle.schema.clone(),
        class: dynamic_bundle.class.clone(),
        environment: dynamic_bundle.environment.clone(),
        aspen_rev: dynamic_bundle.aspen_rev.clone(),
        binding_ref: dynamic_bundle.binding_ref.clone(),
        entries: dynamic_bundle
            .entries
            .iter()
            .map(|entry| crate::live_reliability::campaign::bundle::Run {
                run_id: entry.run_id.clone(),
                artifacts: entry.artifacts.clone(),
            })
            .collect(),
    };
    let static_decl = crate::live_reliability::campaign::contentselections::declaration(&projected_static.environment);
    let mut static_reader =
        |path: &str| files.get(path).cloned().ok_or(crate::live_reliability::campaign::bundle::Issue::Read);
    assert_eq!(
        crate::live_reliability::campaign::bundle::verify(&projected_static, &static_decl, &mut static_reader),
        Err(crate::live_reliability::campaign::bundle::Issue::Schema)
    );
    let mut forged_schema = projected_static;
    forged_schema.schema = crate::live_reliability::campaign::bundle::SCHEMA.into();
    assert_eq!(
        crate::live_reliability::campaign::bundle::verify(&forged_schema, &static_decl, &mut static_reader),
        Err(crate::live_reliability::campaign::bundle::Issue::Class)
    );
}

// Control (2): Valid live-raft-static-v1 bundle offered to dynamic verifier -> DENIED.
// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn control_02_static_bundle_offered_to_dynamic_verifier_is_denied() {
    let site = crate::live_reliability::campaign::contentfixtures::Site::fixture();
    let restart = crate::live_reliability::campaign::contentfixtures::workload(
        crate::live_reliability::intake::fixture::Scenario::restart(),
        "run-static-1",
        &site,
    );
    let (static_input, static_files) = crate::live_reliability::campaign::contentfixtures::bundled(
        "crash-and-restart",
        &site,
        vec![("run-static-1", restart)],
    );
    let static_assembled = crate::live_reliability::campaign::contentfixtures::assemble(&static_input, &static_files)
        .expect("valid static bundle");
    let static_json = serde_json::to_value(&static_assembled.bundle).expect("static json");

    let dynamic_decl = multi_host_declaration();
    let mut rdr = reader_for(&static_files);
    assert_eq!(
        verify_dynamic_bundle_json(&static_json, &dynamic_decl, &mut rdr),
        Err(DynamicIssue::StaticBundleRejected)
    );

    let static_decl_doc =
        crate::live_reliability::campaign::contentselections::declaration_document("onix-home-lan-3vm-v1");
    assert_eq!(parse_dynamic_declaration(&static_decl_doc), Err(DynamicIssue::StaticDeclarationRejected));
}

// Control (5): Self-supplied keys absent from --environment-declaration -> DENIED.
// r[verify molten.consensus.multihost_dynamic_raft_qualification]
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_05_self_supplied_keys_absent_from_declaration_are_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();

    let (input, mut files) =
        build_dynamic_run(&decl, "dynamic-partition-recovery", "run-rogue-key", DynamicRunKind::Partition, &binding);
    let sel_path = format!("run-rogue-key/{SELECTION_FILE}");
    let mut sel: serde_json::Value = serde_json::from_slice(&files[&sel_path]).expect("selection json");
    sel["controller_client_public_key"] = rogue_key().public().to_string().into();
    let sel_bytes = serde_json::to_vec(&sel).expect("sel bytes");
    let new_ref = crate::live_reliability::campaign::digest(&sel_bytes);
    files.insert(sel_path, sel_bytes);
    let sum_path = format!("run-rogue-key/{SUMMARY_FILE}");
    let mut sum: serde_json::Value = serde_json::from_slice(&files[&sum_path]).expect("summary json");
    sum["selection_ref"] = new_ref.into();
    files.insert(sum_path, serde_json::to_vec(&sum).expect("sum bytes"));
    let mut rdr = reader_for(&files);
    assert_eq!(assemble_dynamic_bundle(&input, &decl, &mut rdr), Err(DynamicIssue::SelfSuppliedKeyRejected));

    let (mut artifact, empty) = build_family_artifact(CapabilityFamilyId::DurableRestartCrossHost, &decl, &binding);
    artifact.controller_signature = crate::live_reliability::authority::sign_invocation(
        &rogue_key(),
        &ref_of("rogue-scope"),
        &artifact.header,
        [88; 32],
        1,
    )
    .expect("rogue sign");
    let mut rdr = reader_for(&empty);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::DurableRestartCrossHost, &artifact, &decl, &binding, &mut rdr),
        Err(DynamicIssue::ControllerSignature)
    );
}

// Control (6): Valid digest with wrong run kind for the target class -> DENIED.
// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn control_06_valid_digest_wrong_run_kind_is_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    let (input, files) =
        build_dynamic_run(&decl, "dynamic-partition-recovery", "run-wrong-kind", DynamicRunKind::NoFault, &binding);
    let mut rdr = reader_for(&files);
    assert_eq!(assemble_dynamic_bundle(&input, &decl, &mut rdr), Err(DynamicIssue::RunKindInadmissible));
}

// Control (7): VM reboot substituted for mandatory single-member-disk-loss -> DENIED.
// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn control_07_vm_reboot_substituted_for_single_member_disk_loss_is_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();

    let (input, files) = build_dynamic_run(
        &decl,
        "dynamic-single-member-disk-loss",
        "run-reboot-sub",
        DynamicRunKind::VmReboot,
        &binding,
    );
    let mut rdr = reader_for(&files);
    assert_eq!(assemble_dynamic_bundle(&input, &decl, &mut rdr), Err(DynamicIssue::RebootSubstitutedForDiskLoss));

    let (input2, mut files2) = build_dynamic_run(
        &decl,
        "dynamic-single-member-disk-loss",
        "run-disk-reboot-proof",
        DynamicRunKind::SingleMemberDiskLoss,
        &binding,
    );
    let proof_path = format!("run-disk-reboot-proof/{DISK_LOSS_FILE}");
    let mut proof: serde_json::Value = serde_json::from_slice(&files2[&proof_path]).expect("proof json");
    proof["trigger_mechanism"] = "vm-reboot".into();
    files2.insert(proof_path, serde_json::to_vec(&proof).expect("proof bytes"));
    let mut rdr2 = reader_for(&files2);
    assert_eq!(assemble_dynamic_bundle(&input2, &decl, &mut rdr2), Err(DynamicIssue::RebootSubstitutedForDiskLoss));
}

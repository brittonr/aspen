//! A node state root's selection, installed source files, start-time decision record and
//! re-verified reload.

use super::fixtures::*;

fn install(root: &crate::node_state::DirectoryRoot, files: &super::super::AdmissionFiles) {
    let selection = super::super::Selection {
        schema: super::super::SELECTION_SCHEMA.into(),
        environment: files.environment.clone(),
    };
    let write = |path: &str, bytes: &[u8]| {
        root.write(&crate::node_state::RelativePath::parse(path).expect("path"), bytes).expect("install");
    };
    root.create_dir_all(&crate::node_state::RelativePath::parse("production-admission").expect("dir"))
        .expect("mkdir");
    write(super::super::SELECTION_FILE, &serde_json::to_vec(&selection).expect("selection"));
    write(super::super::POLICY_FILE, &hex::decode(&files.policy_hex).expect("policy"));
    write(super::super::DECLARATION_FILE, &serde_json::to_vec_pretty(&files.declaration).expect("declaration"));
}

fn cohort_parts() -> (Vec<String>, std::collections::BTreeMap<String, std::net::SocketAddr>) {
    let voters = (0..ADDRESSES.len()).map(node_id).collect::<Vec<_>>();
    let endpoints = ADDRESSES
        .iter()
        .enumerate()
        .map(|(index, address)| (node_id(index), std::net::SocketAddr::from((*address, 7500))))
        .collect();
    (voters, endpoints)
}

fn cohort<'a>(
    voters: &'a [String],
    endpoints: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
) -> super::super::CohortMembership<'a> {
    super::super::CohortMembership {
        node_id: &voters[0],
        voters,
        public_endpoints: endpoints,
        peer_bind: std::net::SocketAddr::from((ADDRESSES[0], 7400)),
        client_bind: std::net::SocketAddr::from((ADDRESSES[0], 7600)),
    }
}

/// The workspace guard is returned so the directory outlives the test body.
fn workspace(label: &str) -> (impl Sized, crate::node_state::DirectoryRoot) {
    let workspace = crate::test_support::process_workspace(label).expect("workspace");
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace).expect("node root");
    (workspace, root)
}

fn start(
    root: &crate::node_state::DirectoryRoot,
    source_binding_ref: &str,
) -> crate::failures::Result<Option<super::super::PinnedProductionAdmission>> {
    let (voters, endpoints) = cohort_parts();
    super::super::PinnedProductionAdmission::pin_at_start(root, &cohort(&voters, &endpoints), source_binding_ref)
}

fn record(root: &crate::node_state::DirectoryRoot) -> super::super::PersistedDecision {
    super::super::read_record(root).expect("readable record").expect("persisted record")
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn an_unselected_state_dir_keeps_the_bound_denial() {
    let (_workspace, root) = workspace("production-admission-unselected");
    assert!(start(&root, &startup_binding()).expect("unselected start").is_none());
    assert!(super::super::read_record(&root).expect("no record").is_none());
    let reloaded = super::super::PinnedProductionAdmission::load_pinned(&root, &startup_binding());
    assert!(reloaded.expect("no pin").is_none());
}

// r[verify molten.fabric_consistency.production_admission_consumers]
// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn a_start_on_the_bound_runtime_pins_once_and_readers_reverify_the_persisted_pin() {
    let (_workspace, root) = workspace("production-admission-pinned");
    install(&root, &files());
    let pinned = start(&root, &startup_binding()).expect("pinned start").expect("selected environment");
    assert_eq!(record(&root).decision, molten_coordination_core::roster::ENGINE_DECISION_PASS);
    assert_eq!(record(&root).receipt_ref, pinned.decision().receipt_ref);
    let reloaded = super::super::PinnedProductionAdmission::load_pinned(&root, &startup_binding())
        .expect("reverified pin")
        .expect("persisted pin");
    assert_eq!(reloaded, pinned);
    assert!(
        reloaded
            .admits(crate::fabric_consistency::raft::ProductionClaim::Admitted, &pinned.decision().receipt_ref)
            .expect("pinned claim")
    );
    let other_runtime = super::super::PinnedProductionAdmission::load_pinned(&root, &upgraded_startup_binding());
    assert!(other_runtime.is_err(), "a pin made on another runtime is not this node's");

    let path = crate::node_state::RelativePath::parse(super::super::PIN_FILE).expect("pin path");
    let mut tampered = record(&root);
    tampered.receipt_ref = crate::codec::content_ref_from_bytes(b"substituted-production-decision");
    root.write(&path, &serde_json::to_vec(&tampered).expect("record")).expect("rewrite pin");
    assert!(super::super::PinnedProductionAdmission::load_pinned(&root, &startup_binding()).is_err());
}

// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn an_upgraded_node_keeps_serving_in_the_bound_denial_with_the_mismatch_recorded() {
    let (_workspace, root) = workspace("production-admission-upgraded");
    install(&root, &files());
    assert!(start(&root, &startup_binding()).expect("evidenced start").is_some());

    let upgraded = upgraded_startup_binding();
    let restarted = start(&root, &upgraded).expect("an upgraded start runs instead of failing");
    assert!(restarted.is_none(), "the upgraded start holds no pin");
    let denied = record(&root);
    assert_eq!(denied.decision, molten_coordination_core::roster::ENGINE_DECISION_DENY);
    assert_eq!(denied.source_binding_ref, upgraded);
    let expected = format!(
        "production policy synthetic-lan-policy admits startup source binding {}, not this node's {upgraded}",
        startup_binding()
    );
    assert_eq!(denied.diagnostics, vec![expected]);
    let reloaded = super::super::PinnedProductionAdmission::load_pinned(&root, &upgraded).expect("denial record");
    assert!(reloaded.is_none(), "readers of the upgraded node see no admission");

    let denial = crate::fabric_consistency::raft::production_admission_decision().expect("bound denial");
    assert!(
        crate::fabric_consistency::raft::is_production_accepted(
            crate::fabric_consistency::raft::ProductionClaim::Denied,
            &denial.receipt_ref,
            None,
        )
        .expect("denial")
    );
    let earlier = super::super::PinnedProductionAdmission::pin(
        super::super::VerifiedAdmission::verify(files()).expect("source"),
        &startup_binding(),
    )
    .expect("the evidenced runtime's receipt");
    let claim = &earlier.decision().receipt_ref;
    assert!(
        !crate::fabric_consistency::raft::is_production_accepted(
            crate::fabric_consistency::raft::ProductionClaim::Admitted,
            claim,
            None,
        )
        .expect("old receipt")
    );
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn an_out_of_cohort_or_still_denying_start_fails_instead_of_denying() {
    let (_workspace, root) = workspace("production-admission-refused");
    install(&root, &files());
    let (voters, endpoints) = cohort_parts();
    let binding = startup_binding();
    let start_in = |cohort: &super::super::CohortMembership<'_>| {
        super::super::PinnedProductionAdmission::pin_at_start(&root, cohort, &binding)
    };
    let mut moved = endpoints.clone();
    moved.insert(node_id(1), std::net::SocketAddr::from(([192, 0, 2, 99], 7500)));
    assert!(start_in(&cohort(&voters, &moved)).is_err());
    let mut extra = voters.clone();
    extra.push("node:synthetic-extra".into());
    assert!(start_in(&cohort(&extra, &endpoints)).is_err());
    let mut rebound = cohort(&voters, &endpoints);
    rebound.peer_bind = std::net::SocketAddr::from((ADDRESSES[1], 7400));
    assert!(start_in(&rebound).is_err());
    assert!(start_in(&cohort(&voters, &endpoints)).is_ok());

    let declaration_ref = super::super::parse_declaration(&declaration()).expect("declaration").declaration_ref;
    let mut partial = registration(&declaration_ref);
    partial["environment_policies"][0]["evidence"].as_object_mut().expect("evidence").remove("commit");
    let policy = super::super::production_policy_value(&partial, ENVIRONMENT).expect("partial policy");
    install(&root, &super::super::AdmissionFiles {
        policy_hex: hex::encode(molten_preserves_core::writer::encode_canonical(&policy)),
        ..files()
    });
    assert!(start_in(&cohort(&voters, &endpoints)).is_err(), "a policy for this runtime that denies fails");
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn a_selection_with_missing_files_is_an_error() {
    let (_workspace, root) = workspace("production-admission-incomplete");
    install(&root, &files());
    let policy = crate::node_state::RelativePath::parse(super::super::POLICY_FILE).expect("policy path");
    root.remove_regular_file(&policy).expect("remove policy");
    assert!(super::super::VerifiedAdmission::load(&root).is_err());
    assert!(start(&root, &startup_binding()).is_err());
}

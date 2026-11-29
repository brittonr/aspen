//! A node state root's selection, installed source files, start-time pin and re-verified reload.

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
    write(super::super::APPROVAL_FILE, &serde_json::to_vec(&files.approval).expect("approval"));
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

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn an_unselected_state_dir_keeps_the_bound_denial_and_reads_no_clock() {
    let (_workspace, root) = workspace("production-admission-unselected");
    let (voters, endpoints) = cohort_parts();
    let pinned =
        super::super::PinnedProductionAdmission::pin_at_start(&root, &operator(), &cohort(&voters, &endpoints), || {
            panic!("no clock read without a selection")
        })
        .expect("unselected start");
    assert!(pinned.is_none());
    assert!(super::super::PinnedProductionAdmission::load_pinned(&root, &operator()).expect("no pin").is_none());
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn a_start_pins_once_and_readers_reverify_the_persisted_pin() {
    let (_workspace, root) = workspace("production-admission-pinned");
    install(&root, &files());
    let (voters, endpoints) = cohort_parts();
    let pinned =
        super::super::PinnedProductionAdmission::pin_at_start(&root, &operator(), &cohort(&voters, &endpoints), || {
            Ok(APPROVED_AT + 5)
        })
        .expect("pinned start")
        .expect("selected environment");
    let reloaded = super::super::PinnedProductionAdmission::load_pinned(&root, &operator())
        .expect("reverified pin")
        .expect("persisted pin");
    assert_eq!(reloaded, pinned);
    assert!(reloaded.admits(true, &pinned.decision().receipt_ref).expect("pinned claim"));

    let compiled = super::super::pinned_approval_operator().expect("compiled operator pin");
    assert!(super::super::PinnedProductionAdmission::load_pinned(&root, &compiled).is_err());

    let path = crate::node_state::RelativePath::parse(super::super::PIN_FILE).expect("pin path");
    let mut record: serde_json::Value = serde_json::from_slice(&root.read(&path, 4096).expect("pin")).expect("json");
    record["evaluated_at"] = serde_json::json!(APPROVED_AT + 6);
    root.write(&path, &serde_json::to_vec(&record).expect("record")).expect("rewrite pin");
    assert!(super::super::PinnedProductionAdmission::load_pinned(&root, &operator()).is_err());
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn an_expired_or_out_of_cohort_start_fails_instead_of_denying() {
    let (_workspace, root) = workspace("production-admission-refused");
    install(&root, &files());
    let (voters, endpoints) = cohort_parts();
    let start = |cohort: &super::super::CohortMembership<'_>, now: u64| {
        super::super::PinnedProductionAdmission::pin_at_start(&root, &operator(), cohort, || Ok(now))
    };
    assert!(start(&cohort(&voters, &endpoints), EXPIRES_AT).is_err());
    let mut moved = endpoints.clone();
    moved.insert(node_id(1), std::net::SocketAddr::from(([192, 0, 2, 99], 7500)));
    assert!(start(&cohort(&voters, &moved), APPROVED_AT + 1).is_err());
    let mut extra = voters.clone();
    extra.push("node:synthetic-extra".into());
    assert!(start(&cohort(&extra, &endpoints), APPROVED_AT + 1).is_err());
    let mut rebound = cohort(&voters, &endpoints);
    rebound.peer_bind = std::net::SocketAddr::from((ADDRESSES[1], 7400));
    assert!(start(&rebound, APPROVED_AT + 1).is_err());
    assert!(start(&cohort(&voters, &endpoints), APPROVED_AT + 1).is_ok());
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn a_selection_with_missing_or_unsigned_files_is_an_error() {
    let (_workspace, root) = workspace("production-admission-incomplete");
    install(&root, &files());
    let approval = crate::node_state::RelativePath::parse(super::super::APPROVAL_FILE).expect("approval path");
    root.remove_regular_file(&approval).expect("remove approval");
    assert!(super::super::VerifiedAdmission::load(&root, &operator()).is_err());
    let mut unsigned = files().approval;
    unsigned.signature_hex = "00".repeat(64);
    root.write(&approval, &serde_json::to_vec(&unsigned).expect("approval")).expect("write approval");
    assert!(super::super::VerifiedAdmission::load(&root, &operator()).is_err());
}

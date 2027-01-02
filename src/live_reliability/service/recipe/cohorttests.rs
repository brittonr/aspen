const MEMBER_NAMES: [&str; 5] = ["node-a", "node-b", "node-c", "node-d", "node-e"];
/// The three-member cohort's names.
const NAMES: [&str; 3] = [MEMBER_NAMES[0], MEMBER_NAMES[1], MEMBER_NAMES[2]];

fn workload(endpoints: Vec<String>) -> crate::live_reliability::profile::Register {
    let reference = |label: &str| super::identity(&serde_json::json!({ "cohort-test": label })).unwrap();
    debug_assert!(!endpoints.is_empty());
    debug_assert_eq!(MEMBER_NAMES.len(), 5);
    crate::live_reliability::profile::Register {
        schema: "molten.live-register-profile.v1".into(),
        group: "live-register-group".into(),
        service: "service-registry".into(),
        keys: vec!["live-register".into()],
        initial_value: None,
        values: vec![1, 2, 3],
        generator_ref: reference("generator"),
        adapter_ref: reference("adapter"),
        model_ref: reference("model"),
        outcome_ref: reference("outcome"),
        seed: 29,
        read_weight: 1,
        write_weight: 1,
        clients: vec!["client-a".into(), "client-b".into()],
        endpoints,
        concurrency: 2,
        operations: 32,
        control_operations: 8,
        consistency_model: "register".into(),
        recovery: crate::live_reliability::profile::RecoveryBounds {
            timeout_ms: 30_000,
            stable_membership_observations: 3,
            require_all_endpoint_reads: true,
        },
        evidence: crate::live_reliability::profile::EvidenceBounds {
            max_attempts_per_operation: 1,
            max_events: 256,
            max_uncertain: 16,
            max_bytes: 8_388_608,
            checker_states: 50_000,
            checker_branches: 100_000,
            checker_memo_bytes: 8_388_608,
            checker_reductions: 256,
        },
    }
}

fn member(index: u8) -> super::cohort::Member {
    let host = format!("192.168.1.{}", index + 1);
    super::cohort::Member {
        name: MEMBER_NAMES[usize::from(index)].into(),
        node_id: format!("node:{}", MEMBER_NAMES[usize::from(index)]),
        endpoint: format!("{host}:7500").parse().unwrap(),
        peer_addr: format!("{host}:7400").parse().unwrap(),
        client_bind_addr: format!("{host}:7600").parse().unwrap(),
    }
}

pub(super) fn cohort() -> super::cohort::Description {
    cohort_of(NAMES.len())
}

/// A cohort of the first `count` members.
fn cohort_of(count: usize) -> super::cohort::Description {
    let members = (0u8..).take(count).map(member).collect::<Vec<_>>();
    super::cohort::Description {
        schema: super::cohort::SCHEMA.into(),
        run_id: "cohort-test-run".into(),
        extension_id: "registry-extension".into(),
        source_binding_ref: super::identity(&serde_json::json!({ "cohort-test": "source" })).unwrap(),
        workload: workload(members.iter().map(|member| member.endpoint.to_string()).collect()),
        tick_ms: 100,
        grant_lifetime_ms: 3_600_000,
        members,
    }
}

pub(super) const OPERATOR: [u8; 32] = [41; 32];
pub(super) const CLIENT: [u8; 32] = [42; 32];

/// The disposable probe secret only member `name` holds.
pub(super) fn probe(name: &str) -> [u8; 32] {
    [60 + index(name); 32]
}

/// The disposable transport secret only member `name` holds.
pub(super) fn transport(name: &str) -> [u8; 32] {
    [50 + index(name); 32]
}

fn index(name: &str) -> u8 {
    MEMBER_NAMES
        .iter()
        .zip(0u8..)
        .find(|(candidate, _)| **candidate == name)
        .map(|(_, index)| index)
        .unwrap()
}

pub(super) fn public(secret: &[u8; 32]) -> String {
    iroh::SecretKey::from_bytes(secret).public().to_string()
}

/// The published public keys of the test campaign.
pub(super) fn keys() -> super::cohort::published::PublicKeys {
    keys_for(&NAMES)
}

/// The published public keys of a campaign of the members `names`.
fn keys_for(names: &[&str]) -> super::cohort::published::PublicKeys {
    super::cohort::published::PublicKeys {
        operator: public(&OPERATOR),
        client: public(&CLIENT),
        members: names
            .iter()
            .map(|name| {
                ((*name).into(), super::cohort::published::MemberKeys {
                    probe: public(&probe(name)),
                    transport: public(&transport(name)),
                })
            })
            .collect(),
    }
}

pub(super) fn root(label: &str) -> (crate::test_support::ProcessWorkspace, crate::node_state::DirectoryRoot) {
    let workspace = crate::test_support::process_workspace(label).unwrap();
    let root = crate::node_state::DirectoryRoot::open(AsRef::<std::path::Path>::as_ref(&workspace)).unwrap();
    root.create_layout().unwrap();
    (workspace, root)
}

#[derive(Clone, Copy)]
struct MemberName<'a>(&'a str);

fn provisioned(
    label: &str,
    lowered: &super::cohort::Lowered,
    name: MemberName<'_>,
) -> (crate::test_support::ProcessWorkspace, crate::node_state::DirectoryRoot) {
    let (workspace, root) = root(label);
    crate::live_reliability::authority::provision(&root, crate::live_reliability::authority::ProvisionInput {
        operator_secret: OPERATOR,
        policy: lowered.policy.clone(),
        grant: lowered.grants[name.0].clone(),
        probe: crate::live_reliability::authority::ProbeKey::Secret(probe(name.0)),
    })
    .unwrap();
    (workspace, root)
}

/// Member `node-a` of the test cohort, provisioned under a fresh root with its current signed
/// grant.
pub(in crate::live_reliability::service) fn provisioned_member(
    label: &str,
) -> (crate::test_support::ProcessWorkspace, crate::node_state::DirectoryRoot) {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    provisioned(label, &super::cohort::lower(&cohort(), &keys(), now).unwrap(), MemberName("node-a"))
}

// r[verify molten.testing.live_reliability_authority]
// r[verify molten.testing.live_reliability_transport_key]
#[test]
fn lowered_cohort_provisions_every_member_and_installs_one_transport_key() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let lowered = super::cohort::lower(&cohort(), &keys(), now).unwrap();
    assert_eq!(lowered.grants.keys().map(String::as_str).collect::<Vec<_>>(), NAMES);
    for name in NAMES {
        let grant = &lowered.grants[name];
        let readiness = &lowered.readiness[name];
        assert_eq!(readiness.state.grant_ref, crate::live_reliability::authority::grant_identity(grant).unwrap());
        assert_eq!(readiness.probe_public_key, grant.probe_public_key);
        let (_workspace, root) = provisioned(&format!("cohort-{name}"), &lowered, MemberName(name));
        super::super::install_transport_key(&root, transport(name)).unwrap();
        assert!(super::super::install_transport_key(&root, transport(name)).is_err(), "installed key was replaced");
    }
}

// A guest boot re-lowers the cohort at a later time (the authority unit issues a fresh grant), so
// these two lowerings pin which readiness admission fields a boot-cycle fault may change: the grant
// and the bootstrap bound to it, and nothing else.
// r[verify molten.testing.live_cohort_boot_cycle_readiness]
#[test]
fn independent_lowerings_share_configuration_and_differ_only_in_validity() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let node = super::cohort::lower(&cohort(), &keys(), now).unwrap();
    let controller = super::cohort::lower(&cohort(), &keys(), now + 5_000).unwrap();
    for name in NAMES {
        let (left, right) = (&node.grants[name], &controller.grants[name]);
        assert_eq!(left.configuration, right.configuration);
        assert_eq!((&left.group_ref, &left.client_scope_ref), (&right.group_ref, &right.client_scope_ref));
        assert_ne!(left.expires_at_ms, right.expires_at_ms);
        let (before, after) = (&node.readiness[name], &controller.readiness[name]);
        assert_ne!(before.state.grant_ref, after.state.grant_ref);
        assert_ne!(before.state.bootstrap_ref, after.state.bootstrap_ref);
        let mut reissued = before.state.clone();
        reissued.grant_ref.clone_from(&after.state.grant_ref);
        reissued.bootstrap_ref.clone_from(&after.state.bootstrap_ref);
        assert_eq!(reissued, after.state, "group, membership, generation and transport session stay fixed");
        assert_eq!(before.probe_public_key, after.probe_public_key);
    }
}

// r[verify molten.startup_binding.runtime_profile]
#[test]
fn every_grant_and_the_policy_bind_the_runtime_binding_ref_and_never_a_store_path() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let cohort = cohort();
    let lowered = super::cohort::lower(&cohort, &keys(), now).unwrap();
    let allowed = std::collections::BTreeSet::from([cohort.source_binding_ref.clone()]);
    assert_eq!(lowered.policy.allowed_source_bindings, allowed);
    for name in NAMES {
        assert_eq!(lowered.grants[name].source_binding_ref, cohort.source_binding_ref);
    }
    for selected in [
        "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-molten-node-source-binding-v2",
        "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-molten-node-source-binding-v2-attestation",
    ] {
        let mut by_path = cohort.clone();
        by_path.source_binding_ref = selected.into();
        assert!(super::cohort::lower(&by_path, &keys(), now).is_err(), "{selected}");
    }
}

#[test]
fn lowered_grant_admits_every_lifecycle_command_and_status_only_as_a_probe() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let lowered = super::cohort::lower(&cohort(), &keys(), now).unwrap();
    let (_workspace, root) = provisioned("cohort-lifecycle", &lowered, MemberName("node-a"));
    let authorization = super::super::Authorization::load(&root).unwrap();
    for operation in ["init", "serve", "status", "stop"] {
        authorization.require(super::super::operator::lifecycle::grant_operation(operation)).unwrap();
    }
    assert!(authorization.require("status").is_err(), "a cohort grant names the status probe `probe`");
    assert!(authorization.require(super::super::operator::lifecycle::grant_operation("delete")).is_err());
}

#[test]
fn transport_key_reusing_a_signing_purpose_is_denied() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let lowered = super::cohort::lower(&cohort(), &keys(), now).unwrap();
    let (_workspace, root) = provisioned("cohort-transport-purpose", &lowered, MemberName("node-a"));
    for reused in [probe("node-a"), CLIENT, OPERATOR] {
        assert!(super::super::install_transport_key(&root, reused).is_err());
    }
}

#[test]
fn malformed_cohorts_and_keys_are_denied() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let mut schema = cohort();
    schema.schema = "molten.live-cohort.v0".into();
    let mut endpoints = cohort();
    endpoints.workload.endpoints.reverse();
    let mut duplicate = cohort();
    duplicate.members[2].name = "node-a".into();
    let mut label = cohort();
    label.members[0].name = "Node-A".into();
    let mut lifetime = cohort();
    lifetime.grant_lifetime_ms = 0;
    for denied in [schema, endpoints, duplicate, label, lifetime] {
        assert!(super::cohort::lower(&denied, &keys(), now).is_err());
    }
    let mut missing = keys();
    missing.members.remove("node-c");
    let mut shared = keys();
    shared.client = shared.operator.clone();
    let mut reused = keys();
    reused.members.get_mut("node-b").unwrap().probe = public(&probe("node-a"));
    for denied in [missing, shared, reused] {
        assert!(super::cohort::lower(&cohort(), &denied, now).is_err());
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn five_member_cohort_lowers_onto_the_five_voter_profile_and_other_counts_are_denied() {
    let now = crate::live_reliability::authority::wall_clock_ms().unwrap();
    let lowered = super::cohort::lower(&cohort_of(MEMBER_NAMES.len()), &keys_for(&MEMBER_NAMES), now).unwrap();
    assert_eq!(lowered.grants.keys().map(String::as_str).collect::<Vec<_>>(), MEMBER_NAMES);
    let three = super::cohort::lower(&cohort(), &keys(), now).unwrap();
    assert_ne!(lowered.grants["node-a"].group_ref, three.grants["node-a"].group_ref, "the profile binds the group");
    for name in MEMBER_NAMES {
        let readiness = &lowered.readiness[name];
        let grant_ref = crate::live_reliability::authority::grant_identity(&lowered.grants[name]).unwrap();
        assert_eq!(readiness.state.grant_ref, grant_ref);
    }
    for count in [2, 4] {
        let names = &MEMBER_NAMES[..count];
        let error = super::cohort::lower(&cohort_of(count), &keys_for(names), now).expect_err("unadmitted count");
        assert!(error.to_string().contains("not admitted"), "{count} members: {error}");
    }
}

//! One capability-rooted node root per host: the node daemon lifecycle, explicit operator
//! provisioning, the node-owned transport key and the coordination bootstrap.

/// Source trust selection bytes. Under the fixture source only their identity is read, so a change
/// still forces full readiness re-admission; nothing parses them.
const SOURCE_TRUST_CARRIER: &[u8] = br#"{"schema":"reliability-harness-fixture-source"}"#;
const SOURCE_TRUST_FILE: &str = "source-gate-trust.json";
const OWNER_ONLY: u32 = 0o600;

pub(in super::super) fn node_root(
    material: &super::super::support::cohort::Material,
    node: &super::super::support::cohort::NodeMaterial,
) -> crate::failures::Result<crate::test_support::ProcessWorkspace> {
    let workspace = crate::test_support::process_workspace(&format!("reliability-harness-{}", node.node_id))
        .map_err(crate::failures::Failure::from)?;
    native_node(&workspace, &node.node_id)?;
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace)?;
    root.write(&path(SOURCE_TRUST_FILE)?, SOURCE_TRUST_CARRIER)?;
    crate::live_reliability::authority::provision(&root, crate::live_reliability::authority::ProvisionInput {
        operator_secret: material.operator_secret,
        policy: material.policy.clone(),
        grant: node.grant.clone(),
        probe: crate::live_reliability::authority::ProbeKey::Secret(node.probe_secret),
    })?;
    let key = serde_json::to_vec(&node.transport_secret)
        .map_err(|error| super::super::support::cohort::invalid(error.to_string()))?;
    root.secrets()?
        .write_restricted(&path(super::super::support::cohort::TRANSPORT_KEY_FILE)?, &key, OWNER_ONLY)?;
    bootstrap(&root)?;
    Ok(workspace)
}

/// The native node unit the host requires: initialized, started over the fixture source, with a
/// current passing health receipt.
fn native_node(state_root: &std::path::Path, node_id: &str) -> crate::failures::Result<()> {
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root,
        node_id: &format!("node:{node_id}"),
    })?;
    let root = crate::node_state::DirectoryRoot::open_existing(state_root)?;
    crate::daemon_core::run_local_with_root_fixture_for_tests(&root)?;
    crate::daemon_core::status_local_with_root(&root)?;
    Ok(())
}

/// `molten reliability service init`, under the fixture source.
fn bootstrap(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<()> {
    let authorization = super::super::super::Authorization::load(root)?;
    let source = crate::daemon_core::fixture_source_gate_for_tests()?;
    let (_configuration, group) = super::super::super::Configuration::load(&authorization, &source)?;
    super::super::super::operator::control::initialize(&authorization, &source, &group)?;
    Ok(())
}

fn path(name: &str) -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse(name)
}

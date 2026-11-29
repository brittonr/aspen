//! One capability-rooted node root per host: the node daemon lifecycle, explicit operator
//! provisioning, the node-owned transport key and the coordination bootstrap.

/// Source trust selection bytes. Under the fixture source only their identity is read, so a change
/// still forces full readiness re-admission; nothing parses them.
const SOURCE_TRUST_CARRIER: &[u8] = br#"{"schema":"reliability-harness-fixture-source"}"#;
const SOURCE_TRUST_FILE: &str = "source-gate-trust.json";
const OWNER_ONLY: u32 = 0o600;

pub(super) fn node_root(
    material: &super::cohort::Material,
    node: &super::cohort::NodeMaterial,
) -> crate::error::Result<crate::test_support::ProcessWorkspace> {
    let workspace = crate::test_support::process_workspace(&format!("reliability-harness-{}", node.node_id))
        .map_err(crate::error::Failure::from)?;
    native_node(&workspace, &node.node_id)?;
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace)?;
    root.write(&path(SOURCE_TRUST_FILE)?, SOURCE_TRUST_CARRIER)?;
    crate::live_reliability::authority::provision(&root, crate::live_reliability::authority::ProvisionInput {
        operator_secret: material.operator_secret,
        policy: material.policy.clone(),
        grant: node.grant.clone(),
        probe: crate::live_reliability::authority::ProbeKey::Secret(node.probe_secret),
    })?;
    let key = serde_json::to_vec(&node.transport_secret).map_err(|error| super::cohort::invalid(error.to_string()))?;
    root.secrets()?.write_restricted(&path(super::cohort::TRANSPORT_KEY_FILE)?, &key, OWNER_ONLY)?;
    bootstrap(&root)?;
    Ok(workspace)
}

/// The native node unit the host requires: initialized, started over the fixture source, with a
/// current passing health receipt.
fn native_node(state_root: &std::path::Path, node_id: &str) -> crate::error::Result<()> {
    crate::node_daemon::init_local(&crate::node_daemon::InitInput {
        state_root,
        node_id: &format!("node:{node_id}"),
    })?;
    let root = crate::node_state::DirectoryRoot::open_existing(state_root)?;
    crate::node_daemon::run_local_with_root_fixture_for_tests(&root)?;
    crate::node_daemon::status_local_with_root(&root)?;
    Ok(())
}

/// `molten reliability service init`, under the fixture source.
fn bootstrap(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<()> {
    let authorization = super::super::Authorization::load(root)?;
    let source = crate::node_daemon::fixture_source_gate_for_tests()?;
    let (_configuration, group) = super::super::Configuration::load(&authorization, &source)?;
    super::super::control::initialize(&authorization, &source, &group)?;
    Ok(())
}

fn path(name: &str) -> crate::error::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse(name)
}

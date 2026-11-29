//! Disposable live-cohort operator material: derive unsigned authority inputs from a campaign's
//! published public keys and this host's own secrets, then install a node's transport key after
//! `reliability provision`. Neither signs nor admits.

use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::OpenOptionsExt;

const PUBLIC_MANIFEST: &str = "public/keys.json";

pub(super) struct Paths {
    pub cohort: std::path::PathBuf,
    pub keys: std::path::PathBuf,
    pub node: Option<String>,
    pub controller: bool,
    pub out: std::path::PathBuf,
}

/// A node writes its own `{operator-key,policy,grant,probe-key,transport-key,readiness-admission}.json`
/// from its own secrets; the controller writes one `<member>/{operator-key,policy,grant,probe-key}.json`
/// per member whose probe key is only that member's published probe public key.
pub(super) fn live_authority(paths: Paths) -> molten::error::Result<()> {
    let cohort: molten::live_reliability::service::recipe::cohort::Description = super::read(&paths.cohort)?;
    let manifest = super::read(&paths.keys.join(PUBLIC_MANIFEST))?;
    let keys = molten::live_reliability::service::recipe::cohort::published::admit(&manifest)?;
    let operator =
        held(&paths.keys, molten::live_reliability::service::recipe::cohort::published::OPERATOR_SLOT, &keys.operator)?;
    let now = molten::live_reliability::authority::wall_clock_ms()?;
    let lowered = molten::live_reliability::service::recipe::cohort::lower(&cohort, &keys, now)?;
    let material = Material { lowered: &lowered, keys: &keys, operator };
    match (paths.node, paths.controller) {
        (Some(name), false) => node(&material, &paths.keys, &name, &paths.out),
        (None, true) => controller(&material, &cohort, &paths.keys, &paths.out),
        _ => Err(molten::error::Failure::invalid_harness("select exactly one of --node or --controller")),
    }
}

/// Installs the node-owned transport key into a provisioned coordination root.
pub(super) fn transport_key(state_root: std::path::PathBuf, key: std::path::PathBuf) -> molten::error::Result<()> {
    let root = molten::node_state::DirectoryRoot::open_existing(&state_root)?;
    molten::live_reliability::service::install_transport_key(&root, super::read(&key)?)
}

struct Material<'a> {
    lowered: &'a molten::live_reliability::service::recipe::cohort::Lowered,
    keys: &'a molten::live_reliability::service::recipe::cohort::published::PublicKeys,
    operator: [u8; 32],
}

fn node(material: &Material<'_>, keys: &std::path::Path, name: &str, out: &std::path::Path) -> molten::error::Result<()> {
    let published = material.keys.members.get(name).ok_or_else(|| denied("cohort has no such member"))?;
    let probe = held(keys, molten::live_reliability::service::recipe::cohort::published::PROBE_SLOT, &published.probe)?;
    let transport =
        held(keys, molten::live_reliability::service::recipe::cohort::published::TRANSPORT_SLOT, &published.transport)?;
    authority(material, name, &probe, out)?;
    create(&out.join("transport-key.json"), &transport)?;
    let readiness = material.lowered.readiness.get(name).ok_or_else(|| denied("cohort has no such member"))?;
    create(&out.join("readiness-admission.json"), readiness)
}

fn controller(
    material: &Material<'_>,
    cohort: &molten::live_reliability::service::recipe::cohort::Description,
    keys: &std::path::Path,
    out: &std::path::Path,
) -> molten::error::Result<()> {
    // The adapter signs with the controller's client key; it must be the one every grant names.
    held(keys, molten::live_reliability::service::recipe::cohort::published::CLIENT_SLOT, &material.keys.client)?;
    cohort.members.iter().try_for_each(|member| {
        let published = material.keys.members.get(&member.name).ok_or_else(|| denied("cohort has no such member"))?;
        let probe = molten::live_reliability::authority::PublicProbeKey::new(&published.probe);
        let directory = out.join(&member.name);
        std::fs::DirBuilder::new().mode(0o700).create(&directory).map_err(molten::error::Failure::from)?;
        authority(material, &member.name, &probe, &directory)
    })
}

/// The four files `reliability provision` reads for one member's authority root.
fn authority<P: serde::Serialize>(
    material: &Material<'_>,
    name: &str,
    probe: &P,
    out: &std::path::Path,
) -> molten::error::Result<()> {
    let grant = material.lowered.grants.get(name).ok_or_else(|| denied("cohort has no such member"))?;
    create(&out.join("operator-key.json"), &material.operator)?;
    create(&out.join("policy.json"), &material.lowered.policy)?;
    create(&out.join("grant.json"), grant)?;
    create(&out.join("probe-key.json"), probe)
}

/// This host's own secret for `slot`, admitted only as the key the campaign published for it.
fn held(keys: &std::path::Path, slot: &str, published: &str) -> molten::error::Result<[u8; 32]> {
    let secret = super::read(&keys.join(slot))?;
    molten::live_reliability::service::recipe::cohort::published::require_held(published, &secret)?;
    Ok(secret)
}

/// Owner-only and never replacing: a rerun cannot swap material a later unit already read.
fn create<T: serde::Serialize>(path: &std::path::Path, value: &T) -> molten::error::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|error| denied(error.to_string()))?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(molten::error::Failure::from)?;
    std::io::Write::write_all(&mut file, &bytes).map_err(molten::error::Failure::from)
}

fn denied(message: impl Into<String>) -> molten::error::Failure {
    molten::error::Failure::invalid_harness(message)
}

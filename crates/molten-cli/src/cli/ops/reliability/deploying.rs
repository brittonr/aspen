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

/// A node writes its own
/// `{operator-key,policy,grant,probe-key,transport-key,readiness-admission}.json` from its own
/// secrets; the controller writes one `<member>/{operator-key,policy,grant,probe-key}.json`
/// per member whose probe key is only that member's published probe public key.
pub(super) fn live_authority(paths: Paths) -> molten::failures::Result<()> {
    let cohort: molten::live_reliability::service::recipe::cohort::Description = super::read(&paths.cohort)?;
    let manifest = super::read(&paths.keys.join(PUBLIC_MANIFEST))?;
    let keys = molten::live_reliability::service::recipe::cohort::published::admit(&manifest)?;
    let operator = held(
        &paths.keys,
        molten::live_reliability::service::recipe::cohort::published::OPERATOR_SLOT,
        PublishedKey(&keys.operator),
    )?;
    let now = molten::live_reliability::authority::wall_clock_ms()?;
    let lowered = molten::live_reliability::service::recipe::cohort::lower(&cohort, &keys, now)?;
    let material = Material {
        lowered: &lowered,
        keys: &keys,
        operator,
    };
    debug_assert!(!cohort.members.is_empty());
    debug_assert!(now > 0);
    match (paths.node, paths.controller) {
        (Some(name), false) => node(&material, &paths.keys, &name, &paths.out),
        (None, true) => controller(&material, &cohort, &paths.keys, &paths.out),
        _ => Err(molten::failures::Failure::invalid_harness("select exactly one of --node or --controller")),
    }
}

pub(super) struct TransportKeyPaths {
    pub state_root: std::path::PathBuf,
    pub key: std::path::PathBuf,
}

/// Installs the node-owned transport key into a provisioned coordination root.
pub(super) fn transport_key(paths: TransportKeyPaths) -> molten::failures::Result<()> {
    let root = molten::node_state::DirectoryRoot::open_existing(&paths.state_root)?;
    molten::live_reliability::service::install_transport_key(&root, super::read(&paths.key)?)
}

struct Material<'a> {
    lowered: &'a molten::live_reliability::service::recipe::cohort::Lowered,
    keys: &'a molten::live_reliability::service::recipe::cohort::published::PublicKeys,
    operator: [u8; 32],
}

fn node(
    material: &Material<'_>,
    keys: &std::path::Path,
    name: &str,
    out: &std::path::Path,
) -> molten::failures::Result<()> {
    let published = material.keys.members.get(name).ok_or_else(|| denied("cohort has no such member"))?;
    let probe = held(
        keys,
        molten::live_reliability::service::recipe::cohort::published::PROBE_SLOT,
        PublishedKey(&published.probe),
    )?;
    let transport = held(
        keys,
        molten::live_reliability::service::recipe::cohort::published::TRANSPORT_SLOT,
        PublishedKey(&published.transport),
    )?;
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
) -> molten::failures::Result<()> {
    // The adapter signs with the controller's client key; it must be the one every grant names.
    held(
        keys,
        molten::live_reliability::service::recipe::cohort::published::CLIENT_SLOT,
        PublishedKey(&material.keys.client),
    )?;
    cohort.members.iter().try_for_each(|member| {
        let published = material.keys.members.get(&member.name).ok_or_else(|| denied("cohort has no such member"))?;
        let probe = molten::live_reliability::authority::PublicProbeKey::new(&published.probe);
        let directory = out.join(&member.name);
        std::fs::DirBuilder::new().mode(0o700).create(&directory).map_err(molten::failures::Failure::from)?;
        authority(material, &member.name, &probe, &directory)
    })
}

/// The four files `reliability provision` reads for one member's authority root.
fn authority<P: serde::Serialize>(
    material: &Material<'_>,
    name: &str,
    probe: &P,
    out: &std::path::Path,
) -> molten::failures::Result<()> {
    let grant = material.lowered.grants.get(name).ok_or_else(|| denied("cohort has no such member"))?;
    create(&out.join("operator-key.json"), &material.operator)?;
    create(&out.join("policy.json"), &material.lowered.policy)?;
    create(&out.join("grant.json"), grant)?;
    create(&out.join("probe-key.json"), probe)
}

struct PublishedKey<'a>(&'a str);

/// This host's own secret for `slot`, admitted only as the key the campaign published for it.
fn held(keys: &std::path::Path, slot: &str, published: PublishedKey<'_>) -> molten::failures::Result<[u8; 32]> {
    let secret = super::read(&keys.join(slot))?;
    molten::live_reliability::service::recipe::cohort::published::require_held(published.0, &secret)?;
    Ok(secret)
}

/// Owner-only and never replacing: a rerun cannot swap material a later unit already read.
fn create<T: serde::Serialize>(path: &std::path::Path, value: &T) -> molten::failures::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|error| denied(error.to_string()))?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(molten::failures::Failure::from)?;
    std::io::Write::write_all(&mut file, &bytes).map_err(molten::failures::Failure::from)
}

fn denied(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}

// Operator tooling for live Raft production admission. These commands export and check inputs;
// none installs a policy or admits production by itself.

const MAX_ADMISSION_INPUT_BYTES: u64 = 1_048_576;

pub(super) struct VerifyPaths {
    pub environment: String,
    pub policy: std::path::PathBuf,
    pub declaration: std::path::PathBuf,
    pub source_binding_ref: String,
}

/// Lower `environment`'s policy from a registration export to canonical packed Preserves bytes, and
/// print its ref, the live descriptor's ref and the startup source binding it admits.
pub(super) fn export_policy(
    registration: &std::path::Path,
    environment: &str,
    out: &std::path::Path,
) -> molten::failures::Result<()> {
    let registration: serde_json::Value = super::read(registration)?;
    let value = molten::fabric_consistency::raft::source::production_policy_value(&registration, environment)?;
    let policy = molten_coordination_core::roster::parse_consensus_engine_production_policy(&value)
        .map_err(molten::failures::Failure::from_kernel)?;
    let bytes = molten_preserves_core::writer::encode_canonical(&value);
    std::fs::write(out, &bytes).map_err(molten::failures::Failure::from)?;
    print_json(&serde_json::json!({
        "environment": environment,
        "policy_ref": molten::codec::content_ref_from_bytes(&bytes),
        "descriptor_ref": molten::fabric_consistency::raft::live_descriptor()?.descriptor_ref,
        "source_binding_ref": policy.source_binding_ref,
    }))
}

/// Verify a policy against its declaration for `environment`, then decide on the startup source
/// binding a node would run. A denial is reported and is an error.
pub(super) fn verify_policy(paths: VerifyPaths) -> molten::failures::Result<()> {
    let verified = molten::fabric_consistency::raft::source::VerifiedAdmission::verify(
        molten::fabric_consistency::raft::source::AdmissionFiles {
            environment: paths.environment,
            policy_hex: hex::encode(bounded_input(&paths.policy)?),
            declaration: super::read(&paths.declaration)?,
        },
    )?;
    let decision = verified.decide(&paths.source_binding_ref)?;
    print_json(&serde_json::json!({
        "environment": verified.environment(),
        "declaration_ref": verified.declaration().declaration_ref,
        "policy_ref": verified.policy().policy_ref,
        "policy_source_binding_ref": verified.policy().source_binding_ref,
        "source_binding_ref": paths.source_binding_ref,
        "decision": decision.decision,
        "receipt_ref": decision.receipt_ref,
        "diagnostics": decision.diagnostics,
    }))?;
    if !decision.is_admitted() {
        return Err(denied("production policy does not admit this startup source binding"));
    }
    debug_assert!(decision.is_admitted());
    debug_assert!(!decision.receipt_ref.is_empty());
    Ok(())
}

pub(super) fn bounded_input(path: &std::path::Path) -> molten::failures::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_ADMISSION_INPUT_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_ADMISSION_INPUT_BYTES {
        return Err(denied("input-frame-bound"));
    }
    Ok(bytes)
}

pub(super) fn print_json(value: &serde_json::Value) -> molten::failures::Result<()> {
    let text = serde_json::to_string(value).map_err(|error| denied(error.to_string()))?;
    println!("{text}");
    Ok(())
}

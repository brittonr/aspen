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

// Operator tooling for live Raft production admission. These commands export and check inputs;
// none signs an approval or admits production by itself.

const MAX_ADMISSION_INPUT_BYTES: u64 = 1_048_576;

pub(super) struct VerifyPaths {
    pub environment: String,
    pub policy: std::path::PathBuf,
    pub declaration: std::path::PathBuf,
    pub approval: std::path::PathBuf,
    pub at: Option<u64>,
}

/// Lower `environment`'s policy from a registration export to canonical packed Preserves bytes, and
/// print the refs an operator approval of it must name: the policy's and the live descriptor's.
pub(super) fn export_policy(
    registration: &std::path::Path,
    environment: &str,
    out: &std::path::Path,
) -> molten::error::Result<()> {
    let registration: serde_json::Value = super::read(registration)?;
    let policy = molten::fabric_consistency::raft::source::production_policy_value(&registration, environment)?;
    let bytes = molten_preserves_core::writer::encode_canonical(&policy);
    std::fs::write(out, &bytes).map_err(molten::error::Failure::from)?;
    print_json(&serde_json::json!({
        "environment": environment,
        "policy_ref": molten::preserves_rail::content_ref_from_bytes(&bytes),
        "descriptor_ref": molten::fabric_consistency::raft::live_descriptor()?.descriptor_ref,
    }))
}

/// Canonicalize an operator-authored approval (Preserves text) into the bytes the operator signs.
pub(super) fn encode_approval(text: &std::path::Path, out: &std::path::Path) -> molten::error::Result<()> {
    let text = String::from_utf8(bounded_input(text)?).map_err(|_| denied("approval text is not UTF-8"))?;
    let value = molten::preserves_rail::packed_from_iovalue(&molten::preserves_rail::parse_text(&text)?)?;
    let approval = molten_coordination_core::registry::parse_consensus_engine_operator_approval(&value)
        .map_err(molten::error::Failure::from_kernel)?;
    let bytes = molten_preserves_core::writer::encode_canonical(&value);
    std::fs::write(out, &bytes).map_err(molten::error::Failure::from)?;
    print_json(&serde_json::json!({
        "approval_ref": approval.approval_ref,
        "operator_id": approval.operator_id,
        "environment": approval.environment,
        "approved_at": approval.approved_at,
        "expires_at": approval.expires_at,
    }))
}

/// Verify a signed approval against the pinned operator, the policy and the declaration, then
/// decide at `at` (default: the admitted wall clock). A denial is reported and is an error.
pub(super) fn verify_approval(paths: VerifyPaths) -> molten::error::Result<()> {
    let files = molten::fabric_consistency::raft::source::AdmissionFiles {
        environment: paths.environment,
        policy_hex: hex::encode(bounded_input(&paths.policy)?),
        declaration: super::read(&paths.declaration)?,
        approval: super::read(&paths.approval)?,
    };
    let verified = molten::fabric_consistency::raft::source::VerifiedAdmission::verify(
        files,
        &molten::fabric_consistency::raft::source::pinned_approval_operator()?,
    )?;
    let at = match paths.at {
        Some(at) => at,
        None => molten::live_reliability::authority::wall_clock_ms()? / 1000,
    };
    let decision = verified.decide(at)?;
    print_json(&serde_json::json!({
        "environment": verified.environment(),
        "declaration_ref": verified.declaration().declaration_ref,
        "operator_id": verified.approval().operator_id,
        "approved_at": verified.approval().approved_at,
        "expires_at": verified.approval().expires_at,
        "evaluated_at": at,
        "decision": decision.decision,
        "receipt_ref": decision.receipt_ref,
        "diagnostics": decision.diagnostics,
    }))?;
    if !decision.is_admitted() {
        return Err(denied("production approval does not admit at this time"));
    }
    Ok(())
}

fn bounded_input(path: &std::path::Path) -> molten::error::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(molten::error::Failure::from)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_ADMISSION_INPUT_BYTES + 1), &mut bytes)
        .map_err(molten::error::Failure::from)?;
    if bytes.len() as u64 > MAX_ADMISSION_INPUT_BYTES {
        return Err(denied("input-frame-bound"));
    }
    Ok(bytes)
}

fn print_json(value: &serde_json::Value) -> molten::error::Result<()> {
    let text = serde_json::to_string(value).map_err(|error| denied(error.to_string()))?;
    println!("{text}");
    Ok(())
}

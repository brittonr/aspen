/// Explicit experimental operator provisioning. The operator key is a JSON array of exactly 32
/// secret bytes; the probe key is a node's 32 probe secret bytes or, for a client root, a
/// `molten.live-probe-public-key.v1` document naming only the probe public key.
pub fn run(
    state_root: std::path::PathBuf,
    operator_key: std::path::PathBuf,
    policy: std::path::PathBuf,
    grant: std::path::PathBuf,
    probe_key: std::path::PathBuf,
) -> molten::failures::Result<()> {
    let probe = molten::live_reliability::authority::ProbeKey::admit(super::read(&probe_key)?)?;
    let root = molten::node_state::DirectoryRoot::open(&state_root)?;
    root.create_layout()?;
    molten::live_reliability::authority::provision(&root, molten::live_reliability::authority::ProvisionInput {
        operator_secret: super::read(&operator_key)?,
        policy: super::read(&policy)?,
        grant: super::read(&grant)?,
        probe,
    })
}

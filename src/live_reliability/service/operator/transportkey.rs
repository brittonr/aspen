//! Explicit operator installation of a node's transport key after coordination authority is
//! provisioned. The key file is the one the signed grant configuration names.

const OWNER_ONLY: u32 = 0o600;

// r[impl molten.testing.live_reliability_transport_key]
/// Installs `secret` as the node-owned transport key. Never replaces an installed key, and refuses
/// a key whose public half is the operator, probe or client signing key.
pub fn install_transport_key(root: &crate::node_state::DirectoryRoot, secret: [u8; 32]) -> crate::failures::Result<()> {
    let authorization = super::super::operator::access::Authorization::load(root)?;
    let configuration: super::super::setup::decoder::Configuration =
        serde_json::from_value(authorization.grant().configuration().clone())
            .map_err(|error| denied(error.to_string()))?;
    let public = iroh::SecretKey::from_bytes(&secret).public().to_string();
    let grant = authorization.grant().grant();
    if [&grant.probe_public_key, &grant.client_public_key].contains(&&public)
        || public == authorization.grant().operator_public_key()
    {
        return Err(denied("transport key must be purpose-separated from operator, probe and client"));
    }
    let path = crate::node_state::RelativePath::parse(&configuration.transport.key_file)?;
    let secrets = root.secrets()?;
    if secrets.try_exists(&path)? {
        return Err(denied("operator transport-key installation cannot replace an installed key"));
    }
    let bytes = serde_json::to_vec(&secret).map_err(|error| denied(error.to_string()))?;
    debug_assert_ne!(public, grant.probe_public_key);
    debug_assert!(!bytes.is_empty());
    secrets.write_restricted(&path, &bytes, OWNER_ONLY)
}

fn denied(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

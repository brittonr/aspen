#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trust {
    pub issuer: String,
    pub issuer_key: [u8; 32],
    pub holder: String,
    pub holder_key: [u8; 32],
    pub policy: String,
    pub head_policy_ref: String,
    pub witness_policy_ref: String,
    pub not_before: u64,
    pub expires: u64,
    pub authority_generation: u64,
    pub revoked: Vec<[u8; 32]>,
    pub producer_id: String,
    pub key_id: String,
    pub artifact_public_key: [u8; 32],
    pub key_generation: u64,
    pub role: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credential {
    pub token: String,
    pub nonce: [u8; 32],
    pub signature: Vec<u8>,
    pub proofs: Vec<String>,
    pub artifact_signature: Vec<u8>,
}

impl Trust {
    pub fn identity(&self) -> molten_node_host::error::Result<String> {
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("world-head-operator-trust-v1", vec![
            molten_preserves_shell::string(&self.issuer),
            preserves::IOValue::bytes(self.issuer_key),
            molten_preserves_shell::string(&self.holder),
            preserves::IOValue::bytes(self.holder_key),
            molten_preserves_shell::string(&self.policy),
            molten_preserves_shell::string(&self.head_policy_ref),
            molten_preserves_shell::string(&self.witness_policy_ref),
            molten_preserves_shell::u64_value(self.not_before),
            molten_preserves_shell::u64_value(self.expires),
            molten_preserves_shell::u64_value(self.authority_generation),
            molten_preserves_shell::sequence(
                self.revoked.iter().map(|reference| preserves::IOValue::bytes(*reference)).collect(),
            ),
            molten_preserves_shell::string(&self.producer_id),
            molten_preserves_shell::string(&self.key_id),
            preserves::IOValue::bytes(self.artifact_public_key),
            molten_preserves_shell::u64_value(self.key_generation),
            molten_preserves_shell::string(&self.role),
        ]))
    }
}

pub fn trust_path() -> molten_node_host::error::Result<molten_node_host::node_state::RelativePath> {
    molten_node_host::node_state::RelativePath::parse("world-head-trust.json")
}

pub fn credential_path(claim_ref: &str) -> molten_node_host::error::Result<molten_node_host::node_state::RelativePath> {
    molten_preserves_shell::ContentRef::parse(claim_ref)?;
    molten_node_host::node_state::RelativePath::parse(&format!("world-head-credential-{}.json", &claim_ref[7..]))
}

pub fn install_trust(
    root: &molten_node_host::node_state::DirectoryRoot,
    trust: &Trust,
) -> molten_node_host::error::Result<()> {
    install(root, &trust_path()?, trust)
}

pub fn install_credential(
    root: &molten_node_host::node_state::DirectoryRoot,
    claim_ref: &str,
    credential: &Credential,
) -> molten_node_host::error::Result<()> {
    install(root, &credential_path(claim_ref)?, credential)
}

fn install<T: serde::Serialize>(
    root: &molten_node_host::node_state::DirectoryRoot,
    path: &molten_node_host::node_state::RelativePath,
    value: &T,
) -> molten_node_host::error::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| super::denied())?;
    if bytes.len() > 262_144 {
        return Err(super::denied());
    }
    root.write_new(path, &bytes)
}

pub(super) fn load<T: serde::de::DeserializeOwned>(
    root: &molten_node_host::node_state::DirectoryRoot,
    path: &molten_node_host::node_state::RelativePath,
) -> molten_node_host::error::Result<T> {
    let bytes = root.read(path, 262_144)?;
    serde_json::from_slice(&bytes).map_err(|_| super::denied())
}

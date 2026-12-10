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
    pub fn identity(&self) -> crate::failures::Result<String> {
        crate::codec::canonical_hash(&crate::codec::record("world-head-operator-trust-v1", vec![
            crate::codec::string(&self.issuer),
            preserves::IOValue::bytes(self.issuer_key),
            crate::codec::string(&self.holder),
            preserves::IOValue::bytes(self.holder_key),
            crate::codec::string(&self.policy),
            crate::codec::string(&self.head_policy_ref),
            crate::codec::string(&self.witness_policy_ref),
            crate::codec::u64_value(self.not_before),
            crate::codec::u64_value(self.expires),
            crate::codec::u64_value(self.authority_generation),
            crate::codec::sequence(
                self.revoked.iter().map(|reference| preserves::IOValue::bytes(*reference)).collect(),
            ),
            crate::codec::string(&self.producer_id),
            crate::codec::string(&self.key_id),
            preserves::IOValue::bytes(self.artifact_public_key),
            crate::codec::u64_value(self.key_generation),
            crate::codec::string(&self.role),
        ]))
    }
}

pub fn trust_path() -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse("world-head-trust.json")
}

pub fn credential_path(claim_ref: &str) -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::codec::ContentRef::parse(claim_ref)?;
    crate::node_state::RelativePath::parse(&format!("world-head-credential-{}.json", &claim_ref[7..]))
}

pub fn install_trust(root: &crate::node_state::DirectoryRoot, trust: &Trust) -> crate::failures::Result<()> {
    install(root, &trust_path()?, trust)
}

pub fn install_credential(
    root: &crate::node_state::DirectoryRoot,
    claim_ref: &str,
    credential: &Credential,
) -> crate::failures::Result<()> {
    install(root, &credential_path(claim_ref)?, credential)
}

fn install<T: serde::Serialize>(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
    value: &T,
) -> crate::failures::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| super::denied())?;
    if bytes.len() > 262_144 {
        return Err(super::denied());
    }
    root.write_new(path, &bytes)
}

pub(super) fn load<T: serde::de::DeserializeOwned>(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
) -> crate::failures::Result<T> {
    let bytes = root.read(path, 262_144)?;
    serde_json::from_slice(&bytes).map_err(|_| super::denied())
}

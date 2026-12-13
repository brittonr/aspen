use std::str::FromStr;

use artifact_auth_core::ArtifactStatement;
use molten_core::fabric_crypto_identity::KeyPurpose;
use molten_core::world_head::WorldHeadPolicyRef;
use molten_core::world_head::WorldHeadSignerRole;
use molten_fabric_crypto_identity::IrohEd25519;
use molten_fabric_crypto_identity::production_ed25519_profile;
use molten_fabric_crypto_identity::profile;
use molten_node_host::node_state::Scope;

use super::WorldHeadPortError;
use super::WorldHeadSignatureCarrier;
use super::WorldHeadSignerIdentity;
use super::WorldHeadSigningPort;

pub struct LocalWorldHeadSigningAdapter<'a> {
    adapter: IrohEd25519<'a>,
    producer_id: String,
    allow_generation: bool,
}

/// The crypto profile, entropy profile, backend, and producer a local signing adapter binds.
pub struct SignerIdentity {
    pub profile_ref: String,
    pub entropy_profile_ref: String,
    pub backend_ref: String,
    pub producer_id: String,
    pub allow_generation: bool,
}

impl<'a> LocalWorldHeadSigningAdapter<'a> {
    pub fn new(namespace: &'a Scope, identity: SignerIdentity) -> molten_node_host::error::Result<Self> {
        let SignerIdentity {
            profile_ref,
            entropy_profile_ref,
            backend_ref,
            producer_id,
            allow_generation,
        } = identity;
        let profile = profile(&production_ed25519_profile(profile_ref, entropy_profile_ref))?;
        let adapter = IrohEd25519::new(namespace, profile, backend_ref)?;
        Ok(Self {
            adapter,
            producer_id,
            allow_generation,
        })
    }

    fn resolve(
        &self,
        policy_ref: &WorldHeadPolicyRef,
    ) -> Result<molten_fabric_crypto_identity::ResolvedProductionKey, WorldHeadPortError> {
        self.adapter
            .resolve_or_generate(KeyPurpose::Authority, policy_ref.as_str(), self.allow_generation)
            .map_err(signing_error)
    }
}

impl WorldHeadSigningPort for LocalWorldHeadSigningAdapter<'_> {
    fn signer_identity(
        &mut self,
        role: WorldHeadSignerRole,
        policy_ref: &WorldHeadPolicyRef,
    ) -> Result<WorldHeadSignerIdentity, WorldHeadPortError> {
        let resolved = self.resolve(policy_ref)?;
        let public_key = iroh::PublicKey::from_str(&resolved.public_key)
            .map_err(|_| WorldHeadPortError::new("world-head-public-key", "public key is malformed"))?;
        Ok(WorldHeadSignerIdentity {
            producer_id: self.producer_id.clone(),
            key_id: world_head_signer_key_id(role),
            key_identity: artifact_auth_ed25519::public_key_identity(public_key.as_bytes()),
        })
    }

    fn sign_statement(
        &mut self,
        statement: &ArtifactStatement,
        _role: WorldHeadSignerRole,
        policy_ref: &WorldHeadPolicyRef,
    ) -> Result<WorldHeadSignatureCarrier, WorldHeadPortError> {
        let resolved = self.resolve(policy_ref)?;
        let signed = self
            .adapter
            .sign_artifact_auth_statement(&resolved.handle.handle, statement, policy_ref.as_str())
            .map_err(signing_error)?;
        let public_key = iroh::PublicKey::from_str(&signed.public_key)
            .map_err(|_| WorldHeadPortError::new("world-head-public-key", "public key is malformed"))?;
        Ok(WorldHeadSignatureCarrier {
            producer_id: statement.producer_id.clone(),
            key_id: statement.key_id.clone(),
            public_key_bytes: public_key.as_bytes().to_vec(),
            signature_bytes: signed.signature_bytes,
            key_generation: resolved.handle.handle.generation,
        })
    }
}

const SIGNER_KEY_ID_PREFIX: &str = "world-head-";
const SIGNER_KEY_ID_SUFFIX: &str = "-authority-key";

/// The signed Artifact Auth key id naming a world-head signer role.
pub fn world_head_signer_key_id(role: WorldHeadSignerRole) -> String {
    format!("{SIGNER_KEY_ID_PREFIX}{}{SIGNER_KEY_ID_SUFFIX}", role.as_str())
}

/// The role a trusted, signed key id names; `None` when the key id names no world-head role.
pub fn world_head_signer_role(key_id: &str) -> Option<WorldHeadSignerRole> {
    let role = key_id.strip_prefix(SIGNER_KEY_ID_PREFIX)?.strip_suffix(SIGNER_KEY_ID_SUFFIX)?;
    WorldHeadSignerRole::parse(role).ok()
}

fn signing_error(error: molten_node_host::error::Failure) -> WorldHeadPortError {
    WorldHeadPortError::new("world-head-signing", error.to_string())
}

//! The disposable OnixOS campaign keys a live cohort is lowered from.
//!
//! The runner keeps each secret on its owner: a node holds only its own `probe.key` and
//! `transport.key`, the controller only `client.key`, and every VM the campaign issuer
//! `operator.key`. Every VM receives all public keys in one `onixos.live-public-keys.v1` manifest.
//! Lowering reads only that manifest; a host's own secrets are admitted only when their public
//! halves are the published keys of their slots.

pub const MANIFEST_SCHEMA: &str = "onixos.live-public-keys.v1";
const ALGORITHM: &str = "ed25519";
pub const OPERATOR_SLOT: &str = "operator.key";
pub const CLIENT_SLOT: &str = "client.key";
pub const PROBE_SLOT: &str = "probe.key";
pub const TRANSPORT_SLOT: &str = "transport.key";

/// `public/keys.json` as the OnixOS runner publishes it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    pub algorithm: String,
    pub shared: std::collections::BTreeMap<String, Entry>,
    pub nodes: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Entry>>,
}

/// One raw 32-byte Ed25519 public key in both published spellings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub bytes: [u8; 32],
    pub hex: String,
}

/// Every public key of one campaign, as Molten spells them in policy and grants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKeys {
    pub operator: String,
    pub client: String,
    pub members: std::collections::BTreeMap<String, MemberKeys>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberKeys {
    pub probe: String,
    pub transport: String,
}

// r[impl molten.testing.live_reliability_authority]
/// Admits the manifest: exact schema and algorithm, both spellings of every key equal, and the
/// operator, client, probe and transport slots present.
pub fn admit(manifest: &Manifest) -> crate::failures::Result<PublicKeys> {
    if manifest.schema != MANIFEST_SCHEMA || manifest.algorithm != ALGORITHM {
        return Err(invalid("public-key manifest schema or algorithm is not admitted"));
    }
    let members: std::collections::BTreeMap<String, MemberKeys> = manifest
        .nodes
        .iter()
        .map(|(name, slots)| {
            let keys = MemberKeys {
                probe: slot(slots, PROBE_SLOT)?,
                transport: slot(slots, TRANSPORT_SLOT)?,
            };
            Ok((name.clone(), keys))
        })
        .collect::<crate::failures::Result<_>>()?;
    let operator = slot(&manifest.shared, OPERATOR_SLOT)?;
    let client = slot(&manifest.shared, CLIENT_SLOT)?;
    debug_assert_eq!(members.len(), manifest.nodes.len());
    debug_assert!(!operator.is_empty() && !client.is_empty());
    Ok(PublicKeys {
        operator,
        client,
        members,
    })
}

/// Admits a held secret only when its public half is the key published for its slot.
pub fn require_held(published: &str, secret: &[u8; 32]) -> crate::failures::Result<()> {
    if iroh::SecretKey::from_bytes(secret).public().to_string() != published {
        return Err(invalid("held secret differs from its published public key"));
    }
    Ok(())
}

fn slot(slots: &std::collections::BTreeMap<String, Entry>, name: &str) -> crate::failures::Result<String> {
    let key = slots.get(name).ok_or_else(|| invalid("public-key manifest omits a required slot"))?;
    if key.hex != hex::encode(key.bytes) {
        return Err(invalid("public-key manifest spellings disagree"));
    }
    iroh::PublicKey::from_bytes(&key.bytes)
        .map(|public| public.to_string())
        .map_err(|_| invalid("public-key manifest names a malformed key"))
}

fn invalid(message: &str) -> crate::failures::Failure {
    super::super::invalid(message)
}

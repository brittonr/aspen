//! Shared cluster key derivation, MAC authentication, and decoded runtime frame types.

/// Maximum authenticated frame size (80 MiB, leaving room for 72 MiB snapshots + framing).
pub const MAX_FRAME_BYTES: usize = 80 * 1024 * 1024;
/// Maximum application snapshot payload size (72 MiB).
pub const MAX_SNAPSHOT_BYTES: usize = 72 * 1024 * 1024;
/// Minimum shared secret length in bytes.
pub const MIN_SECRET_BYTES: usize = 32;

const MAC_DOMAIN: &str = "molten.raft.runtime.frame-mac.v1";
const IROH_KEY_DOMAIN: &str = "molten.raft.runtime.iroh-secret-key.v1";

/// Shared 32-byte cluster key derived from operator secret material.
#[derive(Clone)]
pub struct ClusterKey([u8; blake3::KEY_LEN]);

impl std::fmt::Debug for ClusterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClusterKey([REDACTED])")
    }
}

impl ClusterKey {
    /// Derive a cluster key from raw secret bytes (`>= 32` bytes required).
    pub fn from_secret(secret: &[u8]) -> Result<Self, crate::member::RuntimeError> {
        if secret.len() < MIN_SECRET_BYTES {
            return Err(crate::member::RuntimeError::Config(format!(
                "cluster secret must be at least {MIN_SECRET_BYTES} bytes"
            )));
        }
        let mut hasher = blake3::Hasher::new_derive_key(MAC_DOMAIN);
        hasher.update(secret);
        let key = *hasher.finalize().as_bytes();
        Ok(Self(key))
    }

    /// Deterministically derive a node's Ed25519 Iroh `SecretKey` from `(cluster_key, node_id)`.
    #[must_use]
    pub fn derive_iroh_secret_key(&self, node_id: &str) -> iroh_base::SecretKey {
        let mut hasher = blake3::Hasher::new_derive_key(IROH_KEY_DOMAIN);
        hasher.update(&self.0);
        hasher.update(b"\0");
        hasher.update(node_id.as_bytes());
        let bytes = *hasher.finalize().as_bytes();
        iroh_base::SecretKey::from_bytes(&bytes)
    }

    /// Deterministically derive a peer's public `iroh_base::PublicKey` (`iroh::EndpointId`).
    #[must_use]
    pub fn derive_iroh_endpoint_id(&self, node_id: &str) -> iroh_base::PublicKey {
        self.derive_iroh_secret_key(node_id).public()
    }

    /// Compute the 32-byte BLAKE3 keyed MAC over `payload`.
    #[must_use]
    pub fn mac(&self, payload: &[u8]) -> [u8; blake3::OUT_LEN] {
        *blake3::keyed_hash(&self.0, payload).as_bytes()
    }

    /// Constant-time verification of a 32-byte BLAKE3 keyed MAC.
    #[must_use]
    pub fn verify_mac(&self, payload: &[u8], expected: &[u8; blake3::OUT_LEN]) -> bool {
        let actual = blake3::keyed_hash(&self.0, payload);
        actual == blake3::Hash::from_bytes(*expected)
    }
}

/// Optional genesis-seed snapshot piggybacked on a bootstrap leader's frame for unseeded followers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenesisSeedPayload {
    pub snapshot_index: u64,
    pub snapshot_term: u64,
    pub application_state_ref: String,
    pub bytes: Vec<u8>,
}

/// Decoded, authenticated runtime frame delivered between Raft peers.
#[derive(Clone, Debug)]
pub struct RuntimeFrame {
    pub envelope: molten_raft_core::model::ReplicaMessageEnvelope,
    /// Content-addressed command payloads (`command_ref -> raw bytes`) attached to `AppendEntries`.
    pub command_payloads: std::collections::BTreeMap<String, Vec<u8>>,
    /// Content-addressed snapshot image bytes attached to `InstallSnapshot`.
    pub snapshot_bytes: Option<Vec<u8>>,
    /// Whether the sender has completed genesis seeding (or runs in `Immediate` mode).
    pub sender_seeded: bool,
    /// Whether the sender is the designated genesis bootstrap seed node.
    pub bootstrap_seed: bool,
    /// Optional genesis-seed snapshot shipped to an unseeded follower.
    pub genesis_seed: Option<GenesisSeedPayload>,
}

impl RuntimeFrame {
    /// Whether this frame carries a snapshot transfer (routed to the non-HOL-blocking snapshot
    /// lane).
    #[must_use]
    pub const fn is_snapshot(&self) -> bool {
        matches!(self.envelope.message, molten_raft_core::model::Message::InstallSnapshot { .. })
            || self.genesis_seed.is_some()
    }
}

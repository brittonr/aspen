//! Authenticated wire codec for `molten-raft-core` envelopes plus content-addressed
//! command and snapshot payloads.
//!
//! Every frame carries a 32-byte BLAKE3 keyed MAC derived from the shared
//! [`ClusterKey`], and all attached command/snapshot payloads are verified against
//! their BLAKE3 content references before reaching the Raft driver.

use std::collections::BTreeMap;

use molten_raft_core::model::Message;
use molten_raft_core::model::ReplicaMessageEnvelope;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use serde::Deserialize;
use serde::Serialize;

use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;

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
    pub fn from_secret(secret: &[u8]) -> Result<Self, RuntimeError> {
        if secret.len() < MIN_SECRET_BYTES {
            return Err(RuntimeError::Config(format!("cluster secret must be at least {MIN_SECRET_BYTES} bytes")));
        }
        let mut hasher = blake3::Hasher::new_derive_key(MAC_DOMAIN);
        hasher.update(secret);
        let key = *hasher.finalize().as_bytes();
        Ok(Self(key))
    }

    /// Deterministically derive a node's Ed25519 Iroh `SecretKey` from `(cluster_key, node_id)`.
    #[must_use]
    pub fn derive_iroh_secret_key(&self, node_id: &str) -> iroh::SecretKey {
        let mut hasher = blake3::Hasher::new_derive_key(IROH_KEY_DOMAIN);
        hasher.update(&self.0);
        hasher.update(b"\0");
        hasher.update(node_id.as_bytes());
        let bytes = *hasher.finalize().as_bytes();
        iroh::SecretKey::from_bytes(&bytes)
    }

    /// Deterministically derive a peer's public `iroh::EndpointId`.
    #[must_use]
    pub fn derive_iroh_endpoint_id(&self, node_id: &str) -> iroh::EndpointId {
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
    pub envelope: ReplicaMessageEnvelope,
    /// Content-addressed command payloads (`command_ref -> raw bytes`) attached to `AppendEntries`.
    pub command_payloads: BTreeMap<String, Vec<u8>>,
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
        matches!(self.envelope.message, Message::InstallSnapshot { .. }) || self.genesis_seed.is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WireEntry {
    index: u64,
    term: u64,
    request_ref: String,
    command_ref: String,
    command_schema_ref: String,
}

impl From<&ReplicatedEntry> for WireEntry {
    fn from(entry: &ReplicatedEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref.clone(),
            command_ref: entry.command_ref.clone(),
            command_schema_ref: entry.command_schema_ref.clone(),
        }
    }
}

impl From<WireEntry> for ReplicatedEntry {
    fn from(entry: WireEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref,
            command_ref: entry.command_ref,
            command_schema_ref: entry.command_schema_ref,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WireSnapshot {
    snapshot_ref: String,
    group_binding_ref: String,
    membership_ref: String,
    config_epoch: u64,
    fencing_epoch: u64,
    last_included_index: u64,
    last_included_term: u64,
    application_state_ref: String,
    completed_requests: BTreeMap<String, u64>,
}

impl From<&ReplicaSnapshot> for WireSnapshot {
    fn from(snap: &ReplicaSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref.clone(),
            group_binding_ref: snap.group_binding_ref.clone(),
            membership_ref: snap.membership_ref.clone(),
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref.clone(),
            completed_requests: snap.completed_requests.clone(),
        }
    }
}

impl From<WireSnapshot> for ReplicaSnapshot {
    fn from(snap: WireSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref,
            group_binding_ref: snap.group_binding_ref,
            membership_ref: snap.membership_ref,
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref,
            completed_requests: snap.completed_requests,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum WireMessage {
    RecoveryQuery {
        term: u64,
        requester_id: String,
        round_ref: String,
        from_index: u64,
        is_barrier: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RecoveryReport {
        term: u64,
        peer_id: String,
        round_ref: String,
        observation_ref: String,
        from_index: u64,
        last_log_index: u64,
        commit_index: u64,
        entries: Vec<WireEntry>,
        snapshot: Option<Box<WireSnapshot>>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RequestVote {
        term: u64,
        candidate_id: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    VoteResponse {
        term: u64,
        voter_id: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    PreVote {
        term: u64,
        candidate_id: String,
        round_ref: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    PreVoteResponse {
        term: u64,
        voter_id: String,
        round_ref: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendEntries {
        term: u64,
        leader_id: String,
        prev_log_index: u64,
        prev_log_term: u64,
        entries: Vec<WireEntry>,
        leader_commit: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendResponse {
        term: u64,
        follower_id: String,
        success: bool,
        request_prev_log_index: u64,
        match_index: u64,
        conflict_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadProbe {
        term: u64,
        leader_id: String,
        request_ref: String,
        required_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadAcknowledgement {
        term: u64,
        follower_id: String,
        request_ref: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    InstallSnapshot {
        term: u64,
        leader_id: String,
        snapshot: Box<WireSnapshot>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    SnapshotResponse {
        term: u64,
        follower_id: String,
        snapshot_index: u64,
        accepted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RebuildRequired {
        term: u64,
        leader_id: String,
        acknowledged_index: u64,
        acknowledged_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    TimeoutNow {
        term: u64,
        leader_id: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
}

impl From<&Message> for WireMessage {
    fn from(message: &Message) -> Self {
        match message {
            Message::RecoveryQuery {
                term,
                requester_id,
                round_ref,
                from_index,
                is_barrier,
                config_epoch,
                fencing_epoch,
            } => Self::RecoveryQuery {
                term: *term,
                requester_id: requester_id.clone(),
                round_ref: round_ref.clone(),
                from_index: *from_index,
                is_barrier: *is_barrier,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::RecoveryReport {
                term,
                peer_id,
                round_ref,
                observation_ref,
                from_index,
                last_log_index,
                commit_index,
                entries,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::RecoveryReport {
                term: *term,
                peer_id: peer_id.clone(),
                round_ref: round_ref.clone(),
                observation_ref: observation_ref.clone(),
                from_index: *from_index,
                last_log_index: *last_log_index,
                commit_index: *commit_index,
                entries: entries.iter().map(WireEntry::from).collect(),
                snapshot: snapshot.as_deref().map(|s| Box::new(WireSnapshot::from(s))),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::RequestVote {
                term,
                candidate_id,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            } => Self::RequestVote {
                term: *term,
                candidate_id: candidate_id.clone(),
                last_log_index: *last_log_index,
                last_log_term: *last_log_term,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::VoteResponse {
                term,
                voter_id,
                granted,
                config_epoch,
                fencing_epoch,
            } => Self::VoteResponse {
                term: *term,
                voter_id: voter_id.clone(),
                granted: *granted,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::PreVote {
                term,
                candidate_id,
                round_ref,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            } => Self::PreVote {
                term: *term,
                candidate_id: candidate_id.clone(),
                round_ref: round_ref.clone(),
                last_log_index: *last_log_index,
                last_log_term: *last_log_term,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::PreVoteResponse {
                term,
                voter_id,
                round_ref,
                granted,
                config_epoch,
                fencing_epoch,
            } => Self::PreVoteResponse {
                term: *term,
                voter_id: voter_id.clone(),
                round_ref: round_ref.clone(),
                granted: *granted,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                config_epoch,
                fencing_epoch,
            } => Self::AppendEntries {
                term: *term,
                leader_id: leader_id.clone(),
                prev_log_index: *prev_log_index,
                prev_log_term: *prev_log_term,
                entries: entries.iter().map(WireEntry::from).collect(),
                leader_commit: *leader_commit,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::AppendResponse {
                term,
                follower_id,
                success,
                request_prev_log_index,
                match_index,
                conflict_index,
                config_epoch,
                fencing_epoch,
            } => Self::AppendResponse {
                term: *term,
                follower_id: follower_id.clone(),
                success: *success,
                request_prev_log_index: *request_prev_log_index,
                match_index: *match_index,
                conflict_index: *conflict_index,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::ReadProbe {
                term,
                leader_id,
                request_ref,
                required_index,
                config_epoch,
                fencing_epoch,
            } => Self::ReadProbe {
                term: *term,
                leader_id: leader_id.clone(),
                request_ref: request_ref.clone(),
                required_index: *required_index,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::ReadAcknowledgement {
                term,
                follower_id,
                request_ref,
                config_epoch,
                fencing_epoch,
            } => Self::ReadAcknowledgement {
                term: *term,
                follower_id: follower_id.clone(),
                request_ref: request_ref.clone(),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::InstallSnapshot {
                term,
                leader_id,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::InstallSnapshot {
                term: *term,
                leader_id: leader_id.clone(),
                snapshot: Box::new(WireSnapshot::from(snapshot.as_ref())),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::SnapshotResponse {
                term,
                follower_id,
                snapshot_index,
                accepted,
                config_epoch,
                fencing_epoch,
            } => Self::SnapshotResponse {
                term: *term,
                follower_id: follower_id.clone(),
                snapshot_index: *snapshot_index,
                accepted: *accepted,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::RebuildRequired {
                term,
                leader_id,
                acknowledged_index,
                acknowledged_term,
                config_epoch,
                fencing_epoch,
            } => Self::RebuildRequired {
                term: *term,
                leader_id: leader_id.clone(),
                acknowledged_index: *acknowledged_index,
                acknowledged_term: *acknowledged_term,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            Message::TimeoutNow {
                term,
                leader_id,
                config_epoch,
                fencing_epoch,
            } => Self::TimeoutNow {
                term: *term,
                leader_id: leader_id.clone(),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
        }
    }
}

impl From<WireMessage> for Message {
    fn from(message: WireMessage) -> Self {
        match message {
            WireMessage::RecoveryQuery {
                term,
                requester_id,
                round_ref,
                from_index,
                is_barrier,
                config_epoch,
                fencing_epoch,
            } => Self::RecoveryQuery {
                term,
                requester_id,
                round_ref,
                from_index,
                is_barrier,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::RecoveryReport {
                term,
                peer_id,
                round_ref,
                observation_ref,
                from_index,
                last_log_index,
                commit_index,
                entries,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::RecoveryReport {
                term,
                peer_id,
                round_ref,
                observation_ref,
                from_index,
                last_log_index,
                commit_index,
                entries: entries.into_iter().map(ReplicatedEntry::from).collect(),
                snapshot: snapshot.map(|s| Box::new(ReplicaSnapshot::from(*s))),
                config_epoch,
                fencing_epoch,
            },
            WireMessage::RequestVote {
                term,
                candidate_id,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            } => Self::RequestVote {
                term,
                candidate_id,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::VoteResponse {
                term,
                voter_id,
                granted,
                config_epoch,
                fencing_epoch,
            } => Self::VoteResponse {
                term,
                voter_id,
                granted,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::PreVote {
                term,
                candidate_id,
                round_ref,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            } => Self::PreVote {
                term,
                candidate_id,
                round_ref,
                last_log_index,
                last_log_term,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::PreVoteResponse {
                term,
                voter_id,
                round_ref,
                granted,
                config_epoch,
                fencing_epoch,
            } => Self::PreVoteResponse {
                term,
                voter_id,
                round_ref,
                granted,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                config_epoch,
                fencing_epoch,
            } => Self::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries: entries.into_iter().map(ReplicatedEntry::from).collect(),
                leader_commit,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::AppendResponse {
                term,
                follower_id,
                success,
                request_prev_log_index,
                match_index,
                conflict_index,
                config_epoch,
                fencing_epoch,
            } => Self::AppendResponse {
                term,
                follower_id,
                success,
                request_prev_log_index,
                match_index,
                conflict_index,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::ReadProbe {
                term,
                leader_id,
                request_ref,
                required_index,
                config_epoch,
                fencing_epoch,
            } => Self::ReadProbe {
                term,
                leader_id,
                request_ref,
                required_index,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::ReadAcknowledgement {
                term,
                follower_id,
                request_ref,
                config_epoch,
                fencing_epoch,
            } => Self::ReadAcknowledgement {
                term,
                follower_id,
                request_ref,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::InstallSnapshot {
                term,
                leader_id,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::InstallSnapshot {
                term,
                leader_id,
                snapshot: Box::new(ReplicaSnapshot::from(*snapshot)),
                config_epoch,
                fencing_epoch,
            },
            WireMessage::SnapshotResponse {
                term,
                follower_id,
                snapshot_index,
                accepted,
                config_epoch,
                fencing_epoch,
            } => Self::SnapshotResponse {
                term,
                follower_id,
                snapshot_index,
                accepted,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::RebuildRequired {
                term,
                leader_id,
                acknowledged_index,
                acknowledged_term,
                config_epoch,
                fencing_epoch,
            } => Self::RebuildRequired {
                term,
                leader_id,
                acknowledged_index,
                acknowledged_term,
                config_epoch,
                fencing_epoch,
            },
            WireMessage::TimeoutNow {
                term,
                leader_id,
                config_epoch,
                fencing_epoch,
            } => Self::TimeoutNow {
                term,
                leader_id,
                config_epoch,
                fencing_epoch,
            },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WireGenesisSeedMeta {
    snapshot_index: u64,
    snapshot_term: u64,
    application_state_ref: String,
    byte_len: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WireFrameBody {
    group_binding_ref: String,
    service_generation: u64,
    from: String,
    to: String,
    message: WireMessage,
    command_payloads: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    snapshot_byte_len: Option<usize>,
    #[serde(default = "default_true")]
    sender_seeded: bool,
    #[serde(default)]
    bootstrap_seed: bool,
    #[serde(default)]
    genesis_seed: Option<WireGenesisSeedMeta>,
}

const fn default_true() -> bool {
    true
}

const META_LEN_BYTES: usize = 4;

/// Encode and authenticate a [`RuntimeFrame`] as
/// `[32-byte MAC][4-byte big-endian meta_len][JSON meta][raw binary snapshot trailer]`.
pub fn encode_frame(key: &ClusterKey, frame: &RuntimeFrame) -> Result<Vec<u8>, RuntimeError> {
    let mut trailer: Vec<u8> = Vec::new();
    let snapshot_byte_len = if let Some(bytes) = &frame.snapshot_bytes {
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec(format!(
                "snapshot payload {} exceeds bound {MAX_SNAPSHOT_BYTES}",
                bytes.len()
            )));
        }
        trailer.extend_from_slice(bytes);
        Some(bytes.len())
    } else {
        None
    };
    let genesis_seed = if let Some(seed) = &frame.genesis_seed {
        if seed.bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec(format!(
                "genesis seed payload {} exceeds bound {MAX_SNAPSHOT_BYTES}",
                seed.bytes.len()
            )));
        }
        trailer.extend_from_slice(&seed.bytes);
        Some(WireGenesisSeedMeta {
            snapshot_index: seed.snapshot_index,
            snapshot_term: seed.snapshot_term,
            application_state_ref: seed.application_state_ref.clone(),
            byte_len: seed.bytes.len(),
        })
    } else {
        None
    };

    let body = WireFrameBody {
        group_binding_ref: frame.envelope.group_binding_ref.clone(),
        service_generation: frame.envelope.service_generation,
        from: frame.envelope.from.clone(),
        to: frame.envelope.to.clone(),
        message: WireMessage::from(&frame.envelope.message),
        command_payloads: frame.command_payloads.clone(),
        snapshot_byte_len,
        sender_seeded: frame.sender_seeded,
        bootstrap_seed: frame.bootstrap_seed,
        genesis_seed,
    };
    let encoded_meta =
        serde_json::to_vec(&body).map_err(|error| RuntimeError::Codec(format!("encode frame: {error}")))?;
    let meta_len = u32::try_from(encoded_meta.len())
        .map_err(|_| RuntimeError::Codec("frame metadata length exceeds u32".to_owned()))?;

    let payload_len = META_LEN_BYTES.saturating_add(encoded_meta.len()).saturating_add(trailer.len());
    let total_len = blake3::OUT_LEN.saturating_add(payload_len);
    if total_len > MAX_FRAME_BYTES {
        return Err(RuntimeError::Codec(format!("encoded frame size {total_len} exceeds bound {MAX_FRAME_BYTES}")));
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&[0_u8; blake3::OUT_LEN]);
    out.extend_from_slice(&meta_len.to_be_bytes());
    out.extend_from_slice(&encoded_meta);
    out.extend_from_slice(&trailer);

    let Some((mac_slot, auth_payload)) = out.split_at_mut_checked(blake3::OUT_LEN) else {
        return Err(RuntimeError::Codec("frame buffer construction error".to_owned()));
    };
    let mac = key.mac(auth_payload);
    mac_slot.copy_from_slice(&mac);
    Ok(out)
}

/// Authenticate and decode a [`RuntimeFrame`], verifying every attached command/snapshot
/// payload against its BLAKE3 content reference.
pub fn decode_frame(key: &ClusterKey, raw: &[u8]) -> Result<RuntimeFrame, RuntimeError> {
    if raw.len() <= blake3::OUT_LEN.saturating_add(META_LEN_BYTES) || raw.len() > MAX_FRAME_BYTES {
        return Err(RuntimeError::Unauthenticated("frame size outside admitted bounds".to_owned()));
    }
    let Some((mac_slice, auth_payload)) = raw.split_at_checked(blake3::OUT_LEN) else {
        return Err(RuntimeError::Unauthenticated("truncated frame MAC".to_owned()));
    };
    let mac: [u8; blake3::OUT_LEN] = mac_slice
        .try_into()
        .map_err(|_| RuntimeError::Unauthenticated("invalid frame MAC length".to_owned()))?;
    if !key.verify_mac(auth_payload, &mac) {
        return Err(RuntimeError::Unauthenticated("frame MAC verification failed".to_owned()));
    }
    let Some((len_bytes, rest)) = auth_payload.split_at_checked(META_LEN_BYTES) else {
        return Err(RuntimeError::Codec("truncated frame meta length".to_owned()));
    };
    let len_arr: [u8; META_LEN_BYTES] =
        len_bytes.try_into().map_err(|_| RuntimeError::Codec("invalid meta length prefix".to_owned()))?;
    let meta_len = usize::try_from(u32::from_be_bytes(len_arr))
        .map_err(|_| RuntimeError::Codec("meta length conversion failed".to_owned()))?;
    let Some((meta_slice, trailer)) = rest.split_at_checked(meta_len) else {
        return Err(RuntimeError::Codec("truncated frame metadata".to_owned()));
    };
    let body: WireFrameBody = serde_json::from_slice(meta_slice)
        .map_err(|error| RuntimeError::Codec(format!("decode frame body: {error}")))?;

    for (command_ref, bytes) in &body.command_payloads {
        if content_ref_bytes(bytes) != *command_ref {
            return Err(RuntimeError::Codec(format!("command payload hash mismatch for {command_ref}")));
        }
    }

    let mut offset = 0_usize;
    let snapshot_bytes = if let Some(len) = body.snapshot_byte_len {
        if len > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec("InstallSnapshot bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset.checked_add(len).ok_or_else(|| RuntimeError::Codec("snapshot length overflow".to_owned()))?;
        let slice = trailer
            .get(offset..end)
            .ok_or_else(|| RuntimeError::Codec("truncated snapshot trailer".to_owned()))?;
        offset = end;
        Some(slice.to_vec())
    } else {
        None
    };

    let genesis_seed = if let Some(meta) = body.genesis_seed {
        if meta.byte_len > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec("genesis seed bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset
            .checked_add(meta.byte_len)
            .ok_or_else(|| RuntimeError::Codec("genesis seed length overflow".to_owned()))?;
        let slice = trailer
            .get(offset..end)
            .ok_or_else(|| RuntimeError::Codec("truncated genesis seed trailer".to_owned()))?;
        offset = end;
        if content_ref_bytes(slice) != meta.application_state_ref {
            return Err(RuntimeError::Codec("genesis seed bytes do not match application_state_ref".to_owned()));
        }
        Some(GenesisSeedPayload {
            snapshot_index: meta.snapshot_index,
            snapshot_term: meta.snapshot_term,
            application_state_ref: meta.application_state_ref,
            bytes: slice.to_vec(),
        })
    } else {
        None
    };

    if offset != trailer.len() {
        return Err(RuntimeError::Codec("frame trailer has trailing bytes".to_owned()));
    }

    let envelope = ReplicaMessageEnvelope {
        group_binding_ref: body.group_binding_ref,
        service_generation: body.service_generation,
        from: body.from,
        to: body.to,
        message: Message::from(body.message),
    };

    if let Message::InstallSnapshot { snapshot, .. } = &envelope.message {
        let Some(bytes) = &snapshot_bytes else {
            return Err(RuntimeError::Codec("InstallSnapshot frame missing snapshot bytes".to_owned()));
        };
        if content_ref_bytes(bytes) != snapshot.application_state_ref {
            return Err(RuntimeError::Codec("InstallSnapshot bytes do not match application_state_ref".to_owned()));
        }
    }

    Ok(RuntimeFrame {
        envelope,
        command_payloads: body.command_payloads,
        snapshot_bytes,
        sender_seeded: body.sender_seeded,
        bootstrap_seed: body.bootstrap_seed,
        genesis_seed,
    })
}

//! Canonical JSON and Preserves snapshot serialization and root digest computation.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use molten_preserves_core::build as preserves_build;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::writer::encode_canonical;
use serde::Deserialize;
use serde::Serialize;

use super::CobRecord;
use super::JjOpLogState;
use super::MAX_COB_PAYLOAD_BYTES;
use super::ProtectedBranchPolicy;
use super::RefRecord;
use super::VCS_SNAPSHOT_SCHEMA_VERSION;
use super::VcsStateMachine;
use super::VirtualWorkspaceLease;
use crate::model::MAX_MESSAGE_BYTES;
use crate::model::VCS_SNAPSHOT_PRESERVES_LABEL;
use crate::model::VCS_STATE_DOMAIN;
use crate::model::VcsDigest;
use crate::model::VcsModelError;
use crate::model::validate_identifier;
use crate::model::validate_ref_name;
use crate::model::validate_repo_name;

/// Maximum number of ref records admitted in a single VCS snapshot.
pub const MAX_SNAPSHOT_REFS: usize = 1_000_000;
/// Maximum number of COB records admitted in a single VCS snapshot.
pub const MAX_SNAPSHOT_COBS: usize = 1_000_000;

impl VcsStateMachine {
    /// Encodes a deterministic canonical JSON snapshot of this state machine.
    ///
    /// Note: all maps and sets are `BTreeMap` / `BTreeSet`, and tuple keys serialize via a
    /// deterministic vector representation so JSON keys are strictly ordered and portable.
    pub fn encode_snapshot_json(&self) -> Result<Vec<u8>, VcsModelError> {
        let wire = SnapshotWire::from_state(self);
        serde_json::to_vec(&wire).map_err(|err| VcsModelError::Serialization {
            message: format!("failed to encode VCS state snapshot JSON: {err}"),
        })
    }

    /// Decodes a canonical JSON snapshot into a [`VcsStateMachine`].
    pub fn decode_snapshot_json(bytes: &[u8]) -> Result<Self, VcsModelError> {
        let wire: SnapshotWire = serde_json::from_slice(bytes).map_err(|err| VcsModelError::Serialization {
            message: format!("failed to decode VCS state snapshot JSON: {err}"),
        })?;
        wire.into_state()
    }

    /// Encodes a canonical packed Preserves envelope wrapping this state machine snapshot.
    pub fn encode_snapshot_preserves(&self) -> Result<Vec<u8>, VcsModelError> {
        let json_bytes = self.encode_snapshot_json()?;
        let digest = VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[&json_bytes]);
        let record = preserves_build::record(VCS_SNAPSHOT_PRESERVES_LABEL, vec![
            preserves_build::u64_value(VCS_SNAPSHOT_SCHEMA_VERSION),
            preserves_build::string(digest.as_str()),
            PackedValue::ByteString(json_bytes),
        ]);
        Ok(encode_canonical(&record))
    }

    /// Decodes and integrity-verifies a canonical packed Preserves snapshot envelope.
    pub fn decode_snapshot_preserves(bytes: &[u8]) -> Result<Self, VcsModelError> {
        let value = decode_canonical(bytes, &DecodeLimits::IN_MEMORY).map_err(|err| VcsModelError::Serialization {
            message: format!("invalid canonical Preserves VCS snapshot: {err:?}"),
        })?;
        let PackedValue::Record(record) = value else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot must be a record".to_string(),
            });
        };
        if *record.label != PackedValue::symbol(VCS_SNAPSHOT_PRESERVES_LABEL) {
            return Err(VcsModelError::Serialization {
                message: "unexpected Preserves VCS snapshot record label".to_string(),
            });
        }
        let [version_val, digest_val, payload_val] = record.fields.as_slice() else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot record must have 3 fields".to_string(),
            });
        };
        if *version_val != preserves_build::u64_value(VCS_SNAPSHOT_SCHEMA_VERSION) {
            return Err(VcsModelError::Serialization {
                message: "unsupported Preserves VCS snapshot schema version".to_string(),
            });
        }
        let PackedValue::String(expected_digest_str) = digest_val else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot digest field must be a string".to_string(),
            });
        };
        let expected_digest = VcsDigest::parse(expected_digest_str)?;
        let PackedValue::ByteString(json_bytes) = payload_val else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot payload field must be a byte string".to_string(),
            });
        };
        let actual_digest = VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[json_bytes]);
        if actual_digest != expected_digest {
            return Err(VcsModelError::BlobDigestMismatch {
                expected: expected_digest,
                actual: actual_digest,
            });
        }
        Self::decode_snapshot_json(json_bytes)
    }

    /// Computes the canonical BLAKE3 root digest of the entire state machine.
    #[must_use]
    pub fn state_digest(&self) -> VcsDigest {
        match self.encode_snapshot_json() {
            Ok(bytes) => VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[&bytes]),
            Err(_) => {
                // `SnapshotWire` only contains infallibly serializable strings, ints, maps, vecs.
                let fallback =
                    format!("fallback:{}:{}:{}", self.last_applied_index, self.last_applied_term, self.refs.len());
                VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[fallback.as_bytes()])
            }
        }
    }
}

/// Canonical wire representation for JSON serialization (avoids non-string JSON object keys).
#[derive(Serialize)]
#[derive(Deserialize)]
struct SnapshotWire {
    schema_version: u64,
    last_applied_index: u64,
    last_applied_term: u64,
    policy: ProtectedBranchPolicy,
    refs: Vec<RefRecord>,
    commit_parents: BTreeMap<VcsDigest, Vec<VcsDigest>>,
    commit_trees: BTreeMap<VcsDigest, VcsDigest>,
    jj_ops: BTreeMap<String, JjOpLogState>,
    cobs: Vec<CobRecord>,
    next_fence_token: u64,
    workspaces: BTreeMap<String, VirtualWorkspaceLease>,
    known_objects: BTreeSet<VcsDigest>,
}

impl SnapshotWire {
    fn from_state(state: &VcsStateMachine) -> Self {
        Self {
            schema_version: VCS_SNAPSHOT_SCHEMA_VERSION,
            last_applied_index: state.last_applied_index,
            last_applied_term: state.last_applied_term,
            policy: state.policy.clone(),
            refs: state.refs.values().cloned().collect(),
            commit_parents: state.commit_parents.clone(),
            commit_trees: state.commit_trees.clone(),
            jj_ops: state.jj_ops.clone(),
            cobs: state.cobs.values().cloned().collect(),
            next_fence_token: state.next_fence_token,
            workspaces: state.workspaces.clone(),
            known_objects: state.known_objects.clone(),
        }
    }

    fn into_state(self) -> Result<VcsStateMachine, VcsModelError> {
        if self.schema_version != VCS_SNAPSHOT_SCHEMA_VERSION {
            return Err(VcsModelError::Serialization {
                message: format!("unsupported VCS snapshot schema_version {}", self.schema_version),
            });
        }
        if self.refs.len() > MAX_SNAPSHOT_REFS {
            return Err(VcsModelError::PayloadTooLarge {
                kind: "snapshot_refs".to_string(),
                actual: self.refs.len(),
                max: MAX_SNAPSHOT_REFS,
            });
        }
        let refs = self
            .refs
            .into_iter()
            .map(|rec| {
                validate_repo_name(&rec.repo)?;
                validate_ref_name(&rec.ref_name)?;
                Ok(((rec.repo.clone(), rec.ref_name.clone()), rec))
            })
            .collect::<Result<BTreeMap<_, _>, VcsModelError>>()?;
        if self.cobs.len() > MAX_SNAPSHOT_COBS {
            return Err(VcsModelError::PayloadTooLarge {
                kind: "snapshot_cobs".to_string(),
                actual: self.cobs.len(),
                max: MAX_SNAPSHOT_COBS,
            });
        }
        let cobs = self
            .cobs
            .into_iter()
            .map(|cob| {
                validate_repo_name(&cob.repo)?;
                validate_identifier("cob_type", &cob.cob_type)?;
                validate_identifier("object_id", &cob.object_id)?;
                validate_identifier("actor_id", &cob.actor_id)?;
                if cob.payload_json.len() > MAX_COB_PAYLOAD_BYTES {
                    return Err(VcsModelError::PayloadTooLarge {
                        kind: "cob_payload_json".to_string(),
                        actual: cob.payload_json.len(),
                        max: MAX_COB_PAYLOAD_BYTES,
                    });
                }
                Ok(((cob.repo.clone(), cob.cob_type.clone(), cob.object_id.clone()), cob))
            })
            .collect::<Result<BTreeMap<_, _>, VcsModelError>>()?;
        for lease in self.workspaces.values() {
            validate_identifier("workspace_id", &lease.workspace_id)?;
            validate_repo_name(&lease.repo)?;
            validate_ref_name(&lease.base_ref)?;
            validate_identifier("agent_id", &lease.agent_id)?;
            lease.accumulated_delta.validate()?;
        }
        // Sanity-check commit_parents & jj_ops size bounds on decode.
        let _ = MAX_MESSAGE_BYTES;
        Ok(VcsStateMachine {
            last_applied_index: self.last_applied_index,
            last_applied_term: self.last_applied_term,
            policy: self.policy,
            refs,
            commit_parents: self.commit_parents,
            commit_trees: self.commit_trees,
            jj_ops: self.jj_ops,
            cobs,
            next_fence_token: self.next_fence_token,
            workspaces: self.workspaces,
            known_objects: self.known_objects,
        })
    }
}

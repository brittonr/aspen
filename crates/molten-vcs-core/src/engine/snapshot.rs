//! Canonical JSON and Preserves snapshot serialization and root digest computation.

use alloc::string::ToString;

/// Maximum number of ref records admitted in a single VCS snapshot.
pub const MAX_SNAPSHOT_REFS: usize = 1_000_000;
/// Maximum number of COB records admitted in a single VCS snapshot.
pub const MAX_SNAPSHOT_COBS: usize = 1_000_000;

impl super::RepositoryStateMachine {
    /// Encodes a deterministic canonical JSON snapshot of this state machine.
    ///
    /// Note: all maps and sets are `BTreeMap` / `BTreeSet`, and tuple keys serialize via a
    /// deterministic vector representation so JSON keys are strictly ordered and portable.
    pub fn encode_snapshot_json(&self) -> Result<alloc::vec::Vec<u8>, crate::model::ModelError> {
        let wire = WireFrame::from_state(self);
        serde_json::to_vec(&wire).map_err(|err| crate::model::ModelError::Serialization {
            message: alloc::format!("failed to encode VCS state snapshot JSON: {err}"),
        })
    }

    /// Decodes a canonical JSON snapshot into a [`super::RepositoryStateMachine`].
    pub fn decode_snapshot_json(bytes: &[u8]) -> Result<Self, crate::model::ModelError> {
        let wire: WireFrame = serde_json::from_slice(bytes).map_err(|err| crate::model::ModelError::Serialization {
            message: alloc::format!("failed to decode VCS state snapshot JSON: {err}"),
        })?;
        wire.into_state()
    }

    /// Encodes a canonical packed Preserves envelope wrapping this state machine snapshot.
    pub fn encode_snapshot_preserves(&self) -> Result<alloc::vec::Vec<u8>, crate::model::ModelError> {
        let json_bytes = self.encode_snapshot_json()?;
        let digest = crate::model::ContentDigest::of_domain_parts(crate::model::VCS_STATE_DOMAIN, &[&json_bytes]);
        let record = molten_preserves_core::build::record(crate::model::VCS_SNAPSHOT_PRESERVES_LABEL, alloc::vec![
            molten_preserves_core::build::u64_value(super::VCS_SNAPSHOT_SCHEMA_VERSION),
            molten_preserves_core::build::string(digest.as_str()),
            molten_preserves_core::model::PackedValue::ByteString(json_bytes),
        ]);
        Ok(molten_preserves_core::writer::encode_canonical(&record))
    }

    /// Decodes and integrity-verifies a canonical packed Preserves snapshot envelope.
    pub fn decode_snapshot_preserves(bytes: &[u8]) -> Result<Self, crate::model::ModelError> {
        let value = molten_preserves_core::reader::decode_canonical(
            bytes,
            &molten_preserves_core::reader::DecodeLimits::IN_MEMORY,
        )
        .map_err(|err| crate::model::ModelError::Serialization {
            message: alloc::format!("invalid canonical Preserves VCS snapshot: {err:?}"),
        })?;
        let molten_preserves_core::model::PackedValue::Record(record) = value else {
            return Err(crate::model::ModelError::Serialization {
                message: "Preserves VCS snapshot must be a record".to_string(),
            });
        };
        if *record.label
            != molten_preserves_core::model::PackedValue::symbol(crate::model::VCS_SNAPSHOT_PRESERVES_LABEL)
        {
            return Err(crate::model::ModelError::Serialization {
                message: "unexpected Preserves VCS snapshot record label".to_string(),
            });
        }
        let [version_val, digest_val, payload_val] = record.fields.as_slice() else {
            return Err(crate::model::ModelError::Serialization {
                message: "Preserves VCS snapshot record must have 3 fields".to_string(),
            });
        };
        if *version_val != molten_preserves_core::build::u64_value(super::VCS_SNAPSHOT_SCHEMA_VERSION) {
            return Err(crate::model::ModelError::Serialization {
                message: "unsupported Preserves VCS snapshot schema version".to_string(),
            });
        }
        let molten_preserves_core::model::PackedValue::String(expected_digest_str) = digest_val else {
            return Err(crate::model::ModelError::Serialization {
                message: "Preserves VCS snapshot digest field must be a string".to_string(),
            });
        };
        let expected_digest = crate::model::ContentDigest::parse(expected_digest_str)?;
        let molten_preserves_core::model::PackedValue::ByteString(json_bytes) = payload_val else {
            return Err(crate::model::ModelError::Serialization {
                message: "Preserves VCS snapshot payload field must be a byte string".to_string(),
            });
        };
        let actual_digest = crate::model::ContentDigest::of_domain_parts(crate::model::VCS_STATE_DOMAIN, &[json_bytes]);
        if actual_digest != expected_digest {
            return Err(crate::model::ModelError::BlobDigestMismatch {
                expected: expected_digest,
                actual: actual_digest,
            });
        }
        debug_assert_eq!(actual_digest, expected_digest);
        debug_assert_eq!(record.fields.len(), 3);
        Self::decode_snapshot_json(json_bytes)
    }

    /// Computes the canonical BLAKE3 root digest of the entire state machine.
    #[must_use]
    pub fn state_digest(&self) -> crate::model::ContentDigest {
        match self.encode_snapshot_json() {
            Ok(bytes) => crate::model::ContentDigest::of_domain_parts(crate::model::VCS_STATE_DOMAIN, &[&bytes]),
            Err(_) => {
                // `WireFrame` only contains infallibly serializable strings, ints, maps, vecs.
                let fallback = alloc::format!(
                    "fallback:{}:{}:{}",
                    self.last_applied_index,
                    self.last_applied_term,
                    self.refs.len()
                );
                crate::model::ContentDigest::of_domain_parts(crate::model::VCS_STATE_DOMAIN, &[fallback.as_bytes()])
            }
        }
    }
}

/// Canonical wire representation for JSON serialization (avoids non-string JSON object keys).
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
struct WireFrame {
    schema_version: u64,
    last_applied_index: u64,
    last_applied_term: u64,
    policy: super::ProtectedBranchPolicy,
    refs: alloc::vec::Vec<super::RefRecord>,
    commit_parents:
        alloc::collections::BTreeMap<crate::model::ContentDigest, alloc::vec::Vec<crate::model::ContentDigest>>,
    commit_trees: alloc::collections::BTreeMap<crate::model::ContentDigest, crate::model::ContentDigest>,
    jj_ops: alloc::collections::BTreeMap<alloc::string::String, super::JjOpLogState>,
    cobs: alloc::vec::Vec<super::CobRecord>,
    next_fence_token: u64,
    workspaces: alloc::collections::BTreeMap<alloc::string::String, super::VirtualWorkspaceLease>,
    known_objects: alloc::collections::BTreeSet<crate::model::ContentDigest>,
}

impl WireFrame {
    fn from_state(state: &super::RepositoryStateMachine) -> Self {
        Self {
            schema_version: super::VCS_SNAPSHOT_SCHEMA_VERSION,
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

    fn into_state(self) -> Result<super::RepositoryStateMachine, crate::model::ModelError> {
        if self.schema_version != super::VCS_SNAPSHOT_SCHEMA_VERSION {
            return Err(crate::model::ModelError::Serialization {
                message: alloc::format!("unsupported VCS snapshot schema_version {}", self.schema_version),
            });
        }
        if self.refs.len() > MAX_SNAPSHOT_REFS {
            return Err(crate::model::ModelError::PayloadTooLarge {
                kind: "snapshot_refs".to_string(),
                actual: self.refs.len(),
                max: MAX_SNAPSHOT_REFS,
            });
        }
        let refs = self
            .refs
            .into_iter()
            .map(|rec| {
                crate::model::validate_repo_name(&rec.repo)?;
                crate::model::validate_ref_name(&rec.ref_name)?;
                Ok(((rec.repo.clone(), rec.ref_name.clone()), rec))
            })
            .collect::<Result<alloc::collections::BTreeMap<_, _>, crate::model::ModelError>>()?;
        if self.cobs.len() > MAX_SNAPSHOT_COBS {
            return Err(crate::model::ModelError::PayloadTooLarge {
                kind: "snapshot_cobs".to_string(),
                actual: self.cobs.len(),
                max: MAX_SNAPSHOT_COBS,
            });
        }
        let cobs = decode_wire_cobs(self.cobs)?;
        for lease in self.workspaces.values() {
            crate::model::validate_identifier(crate::model::IdentifierKind("workspace_id"), &lease.workspace_id)?;
            crate::model::validate_repo_name(&lease.repo)?;
            crate::model::validate_ref_name(&lease.base_ref)?;
            crate::model::validate_identifier(crate::model::IdentifierKind("agent_id"), &lease.agent_id)?;
            lease.accumulated_delta.validate()?;
        }
        debug_assert_eq!(self.schema_version, super::VCS_SNAPSHOT_SCHEMA_VERSION);
        debug_assert!(refs.len() <= MAX_SNAPSHOT_REFS && cobs.len() <= MAX_SNAPSHOT_COBS);
        Ok(super::RepositoryStateMachine {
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

fn decode_wire_cobs(
    cobs: alloc::vec::Vec<super::CobRecord>,
) -> Result<
    alloc::collections::BTreeMap<
        (alloc::string::String, alloc::string::String, alloc::string::String),
        super::CobRecord,
    >,
    crate::model::ModelError,
> {
    cobs.into_iter()
        .map(|cob| {
            crate::model::validate_repo_name(&cob.repo)?;
            crate::model::validate_identifier(crate::model::IdentifierKind("cob_type"), &cob.cob_type)?;
            crate::model::validate_identifier(crate::model::IdentifierKind("object_id"), &cob.object_id)?;
            crate::model::validate_identifier(crate::model::IdentifierKind("actor_id"), &cob.actor_id)?;
            if cob.payload_json.len() > super::MAX_COB_PAYLOAD_BYTES {
                return Err(crate::model::ModelError::PayloadTooLarge {
                    kind: "cob_payload_json".to_string(),
                    actual: cob.payload_json.len(),
                    max: super::MAX_COB_PAYLOAD_BYTES,
                });
            }
            Ok(((cob.repo.clone(), cob.cob_type.clone(), cob.object_id.clone()), cob))
        })
        .collect()
}

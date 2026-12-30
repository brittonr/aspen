//! Protected branch policy and replicated ref, op-log, COB, overlay, and lease record types.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::Serialize;

use super::VcsStateError;
use crate::model::MAX_TREE_ENTRIES;
use crate::model::VcsDigest;
use crate::model::VcsModelError;
use crate::model::VcsTree;
use crate::model::VcsTreeEntry;
use crate::model::validate_relative_path;

/// Proof-carrying merge bundle required to advance protected branches.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ProofCarryingMergeBundle {
    pub cairn_receipt_blake3: VcsDigest,
    pub octet_receipt_blake3: VcsDigest,
    pub valence_receipt_blake3: Option<VcsDigest>,
    pub ucan_grant_digest: VcsDigest,
    pub se_approval_digest: Option<VcsDigest>,
}

/// Branch protection policy enforced inside [`super::VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ProtectedBranchPolicy {
    pub protected_refs: BTreeSet<String>,
    pub require_valence_receipt: bool,
    pub protected_path_prefixes: BTreeSet<String>,
    pub revoked_ucan_grants: BTreeSet<VcsDigest>,
}

impl Default for ProtectedBranchPolicy {
    fn default() -> Self {
        Self::standard()
    }
}

impl ProtectedBranchPolicy {
    /// Returns the standard protected branch policy guarding `refs/heads/main` and
    /// `refs/heads/molten`.
    #[must_use]
    pub fn standard() -> Self {
        let mut protected_refs = BTreeSet::new();
        protected_refs.insert("refs/heads/main".to_string());
        protected_refs.insert("refs/heads/molten".to_string());
        Self {
            protected_refs,
            require_valence_receipt: false,
            protected_path_prefixes: BTreeSet::new(),
            revoked_ucan_grants: BTreeSet::new(),
        }
    }

    /// Returns `true` if `ref_name` is protected by this policy.
    #[must_use]
    pub fn is_protected_ref(&self, ref_name: &str) -> bool {
        self.protected_refs.contains(ref_name)
    }

    /// Returns `true` if any touched path matches a configured protected path prefix.
    #[must_use]
    pub fn requires_se_approval(&self, touched_paths: &[String]) -> bool {
        if self.protected_path_prefixes.is_empty() {
            return false;
        }
        touched_paths.iter().any(|path| {
            self.protected_path_prefixes.iter().any(|prefix| {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/') || prefix.ends_with('/'))
            })
        })
    }

    /// Validates a proof bundle for a protected ref advance.
    pub fn validate_proof_bundle(
        &self,
        repo: &str,
        ref_name: &str,
        bundle: Option<&ProofCarryingMergeBundle>,
        touched_paths: &[String],
    ) -> Result<(), VcsStateError> {
        let Some(bundle) = bundle else {
            return Err(VcsStateError::ProtectedBranchProofMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        };
        if self.revoked_ucan_grants.contains(&bundle.ucan_grant_digest) {
            return Err(VcsStateError::RevokedUcanGrant {
                grant_digest: bundle.ucan_grant_digest.clone(),
            });
        }
        if self.require_valence_receipt && bundle.valence_receipt_blake3.is_none() {
            return Err(VcsStateError::ValenceReceiptMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        }
        if self.requires_se_approval(touched_paths) && bundle.se_approval_digest.is_none() {
            return Err(VcsStateError::ProtectedPathApprovalMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        }
        Ok(())
    }
}

/// Stored reference pointer in [`super::VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct RefRecord {
    pub repo: String,
    pub ref_name: String,
    pub commit_digest: VcsDigest,
    pub updated_log_index: u64,
    pub updated_term: u64,
    pub last_proof: Option<ProofCarryingMergeBundle>,
}

/// Immutable Jujutsu operation node stored in the replicated `OpStore` DAG.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct JjOperation {
    pub repo: String,
    pub op_id: VcsDigest,
    pub parent_ops: Vec<VcsDigest>,
    pub view_digest: VcsDigest,
    pub working_copy_commit: VcsDigest,
    pub origin_node: String,
    pub log_index: u64,
    pub term: u64,
}

/// Per-repository Jujutsu `OpStore` / `OpHeadsStore` state.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct JjOpLogState {
    pub operations: BTreeMap<VcsDigest, JjOperation>,
    pub op_heads: BTreeSet<VcsDigest>,
    pub referenced_as_parent: BTreeSet<VcsDigest>,
}

/// Replicated Radicle Collaborative Object (COB) record with monotonic epoch fencing.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct CobRecord {
    pub repo: String,
    pub cob_type: String,
    pub object_id: String,
    pub epoch: u64,
    pub actor_id: String,
    pub payload_digest: VcsDigest,
    pub payload_json: String,
    pub updated_log_index: u64,
    pub updated_term: u64,
}

/// Compact sorted overlay delta representing copy-on-write edits over a base [`VcsTree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct OverlayDelta {
    pub upserts: BTreeMap<String, VcsTreeEntry>,
    pub deletes: BTreeSet<String>,
}

impl OverlayDelta {
    /// Validates every path in `upserts` and `deletes` and rejects overlapping keys.
    pub fn validate(&self) -> Result<(), VcsModelError> {
        for (key, entry) in &self.upserts {
            validate_relative_path(key)?;
            validate_relative_path(&entry.path)?;
            if key != &entry.path {
                return Err(VcsModelError::InvalidPath {
                    path: key.clone(),
                    reason: format!("overlay map key `{key}` mismatches entry path `{}`", entry.path),
                });
            }
            if self.deletes.contains(key) {
                return Err(VcsModelError::DuplicateTreePath { path: key.clone() });
            }
        }
        for path in &self.deletes {
            validate_relative_path(path)?;
        }
        Ok(())
    }

    /// Applies this overlay delta on top of `base_tree`, yielding a canonical [`VcsTree`].
    pub fn apply_to_tree(&self, base_tree: &VcsTree) -> Result<VcsTree, VcsModelError> {
        self.validate()?;
        if base_tree.entries.len() > MAX_TREE_ENTRIES {
            return Err(VcsModelError::PayloadTooLarge {
                kind: "base_tree_entries".to_string(),
                actual: base_tree.entries.len(),
                max: MAX_TREE_ENTRIES,
            });
        }
        if self.upserts.len() > MAX_TREE_ENTRIES {
            return Err(VcsModelError::PayloadTooLarge {
                kind: "overlay_upserts".to_string(),
                actual: self.upserts.len(),
                max: MAX_TREE_ENTRIES,
            });
        }
        let merged = base_tree
            .entries
            .iter()
            .filter(|entry| !self.deletes.contains(&entry.path))
            .map(|entry| (entry.path.clone(), entry.clone()))
            .chain(self.upserts.iter().map(|(path, entry)| (path.clone(), entry.clone())))
            .collect::<BTreeMap<String, VcsTreeEntry>>();
        VcsTree::from_entries(merged.into_values().collect())
    }
}

/// Copy-on-write virtual workspace lease tracked inside [`super::VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VirtualWorkspaceLease {
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: VcsDigest,
    pub agent_id: String,
    pub fence_token: u64,
    pub acquired_tick: u64,
    pub expires_at_tick: u64,
    pub active: bool,
    pub last_flush_commit: Option<VcsDigest>,
    pub accumulated_delta: OverlayDelta,
}

/// Set-reconciliation delta returned by [`super::VcsStateMachine::compute_missing_objects`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct MissingObjectsDelta {
    pub missing_locally: BTreeSet<VcsDigest>,
    pub missing_remotely: BTreeSet<VcsDigest>,
}

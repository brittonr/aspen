//! Protected branch policy and replicated ref, op-log, COB, overlay, and lease record types.

use alloc::string::ToString;

/// Proof-carrying merge bundle required to advance protected branches.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ProofCarryingMergeBundle {
    pub cairn_receipt_blake3: crate::model::VcsDigest,
    pub octet_receipt_blake3: crate::model::VcsDigest,
    pub valence_receipt_blake3: Option<crate::model::VcsDigest>,
    pub ucan_grant_digest: crate::model::VcsDigest,
    pub se_approval_digest: Option<crate::model::VcsDigest>,
}

/// Branch protection policy enforced inside [`super::VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ProtectedBranchPolicy {
    pub protected_refs: alloc::collections::BTreeSet<alloc::string::String>,
    pub require_valence_receipt: bool,
    pub protected_path_prefixes: alloc::collections::BTreeSet<alloc::string::String>,
    pub revoked_ucan_grants: alloc::collections::BTreeSet<crate::model::VcsDigest>,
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
        let mut protected_refs = alloc::collections::BTreeSet::new();
        protected_refs.insert("refs/heads/main".to_string());
        protected_refs.insert("refs/heads/molten".to_string());
        Self {
            protected_refs,
            require_valence_receipt: false,
            protected_path_prefixes: alloc::collections::BTreeSet::new(),
            revoked_ucan_grants: alloc::collections::BTreeSet::new(),
        }
    }

    /// Returns `true` if `ref_name` is protected by this policy.
    #[must_use]
    pub fn is_protected_ref(&self, ref_name: &str) -> bool {
        self.protected_refs.contains(ref_name)
    }

    /// Returns `true` if any touched path matches a configured protected path prefix.
    #[must_use]
    pub fn requires_se_approval(&self, touched_paths: &[alloc::string::String]) -> bool {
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
        touched_paths: &[alloc::string::String],
    ) -> Result<(), super::VcsStateError> {
        let Some(bundle) = bundle else {
            return Err(super::VcsStateError::ProtectedBranchProofMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        };
        if self.revoked_ucan_grants.contains(&bundle.ucan_grant_digest) {
            return Err(super::VcsStateError::RevokedUcanGrant {
                grant_digest: bundle.ucan_grant_digest.clone(),
            });
        }
        if self.require_valence_receipt && bundle.valence_receipt_blake3.is_none() {
            return Err(super::VcsStateError::ValenceReceiptMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        }
        if self.requires_se_approval(touched_paths) && bundle.se_approval_digest.is_none() {
            return Err(super::VcsStateError::ProtectedPathApprovalMissing {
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
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct RefRecord {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub commit_digest: crate::model::VcsDigest,
    pub updated_log_index: u64,
    pub updated_term: u64,
    pub last_proof: Option<ProofCarryingMergeBundle>,
}

/// Immutable Jujutsu operation node stored in the replicated `OpStore` DAG.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct JjOperation {
    pub repo: alloc::string::String,
    pub op_id: crate::model::VcsDigest,
    pub parent_ops: alloc::vec::Vec<crate::model::VcsDigest>,
    pub view_digest: crate::model::VcsDigest,
    pub working_copy_commit: crate::model::VcsDigest,
    pub origin_node: alloc::string::String,
    pub log_index: u64,
    pub term: u64,
}

/// Per-repository Jujutsu `OpStore` / `OpHeadsStore` state.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct JjOpLogState {
    pub operations: alloc::collections::BTreeMap<crate::model::VcsDigest, JjOperation>,
    pub op_heads: alloc::collections::BTreeSet<crate::model::VcsDigest>,
    pub referenced_as_parent: alloc::collections::BTreeSet<crate::model::VcsDigest>,
}

/// Replicated Radicle Collaborative Object (COB) record with monotonic epoch fencing.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct CobRecord {
    pub repo: alloc::string::String,
    pub cob_type: alloc::string::String,
    pub object_id: alloc::string::String,
    pub epoch: u64,
    pub actor_id: alloc::string::String,
    pub payload_digest: crate::model::VcsDigest,
    pub payload_json: alloc::string::String,
    pub updated_log_index: u64,
    pub updated_term: u64,
}

/// Compact sorted overlay delta representing copy-on-write edits over a base
/// [`crate::model::VcsTree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct OverlayDelta {
    pub upserts: alloc::collections::BTreeMap<alloc::string::String, crate::model::VcsTreeEntry>,
    pub deletes: alloc::collections::BTreeSet<alloc::string::String>,
}

impl OverlayDelta {
    /// Validates every path in `upserts` and `deletes` and rejects overlapping keys.
    pub fn validate(&self) -> Result<(), crate::model::VcsModelError> {
        for (key, entry) in &self.upserts {
            crate::model::validate_relative_path(key)?;
            crate::model::validate_relative_path(&entry.path)?;
            if key != &entry.path {
                return Err(crate::model::VcsModelError::InvalidPath {
                    path: key.clone(),
                    reason: alloc::format!("overlay map key `{key}` mismatches entry path `{}`", entry.path),
                });
            }
            if self.deletes.contains(key) {
                return Err(crate::model::VcsModelError::DuplicateTreePath { path: key.clone() });
            }
        }
        for path in &self.deletes {
            crate::model::validate_relative_path(path)?;
        }
        Ok(())
    }

    /// Applies this overlay delta on top of `base_tree`, yielding a canonical
    /// [`crate::model::VcsTree`].
    pub fn apply_to_tree(
        &self,
        base_tree: &crate::model::VcsTree,
    ) -> Result<crate::model::VcsTree, crate::model::VcsModelError> {
        self.validate()?;
        if base_tree.entries.len() > crate::model::MAX_TREE_ENTRIES {
            return Err(crate::model::VcsModelError::PayloadTooLarge {
                kind: "base_tree_entries".to_string(),
                actual: base_tree.entries.len(),
                max: crate::model::MAX_TREE_ENTRIES,
            });
        }
        if self.upserts.len() > crate::model::MAX_TREE_ENTRIES {
            return Err(crate::model::VcsModelError::PayloadTooLarge {
                kind: "overlay_upserts".to_string(),
                actual: self.upserts.len(),
                max: crate::model::MAX_TREE_ENTRIES,
            });
        }
        let merged = base_tree
            .entries
            .iter()
            .filter(|entry| !self.deletes.contains(&entry.path))
            .map(|entry| (entry.path.clone(), entry.clone()))
            .chain(self.upserts.iter().map(|(path, entry)| (path.clone(), entry.clone())))
            .collect::<alloc::collections::BTreeMap<alloc::string::String, crate::model::VcsTreeEntry>>();
        crate::model::VcsTree::from_entries(merged.into_values().collect())
    }
}

/// Copy-on-write virtual workspace lease tracked inside [`super::VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VirtualWorkspaceLease {
    pub workspace_id: alloc::string::String,
    pub repo: alloc::string::String,
    pub base_ref: alloc::string::String,
    pub base_commit: crate::model::VcsDigest,
    pub agent_id: alloc::string::String,
    pub fence_token: u64,
    pub acquired_tick: u64,
    pub expires_at_tick: u64,
    pub active: bool,
    pub last_flush_commit: Option<crate::model::VcsDigest>,
    pub accumulated_delta: OverlayDelta,
}

/// Set-reconciliation delta returned by [`super::VcsStateMachine::compute_missing_objects`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct MissingObjectsDelta {
    pub missing_locally: alloc::collections::BTreeSet<crate::model::VcsDigest>,
    pub missing_remotely: alloc::collections::BTreeSet<crate::model::VcsDigest>,
}

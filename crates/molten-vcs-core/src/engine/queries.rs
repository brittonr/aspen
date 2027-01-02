//! Read-only ancestry, ref, op-head, COB, and set-reconciliation queries for
//! [`super::RepositoryStateMachine`].

use alloc::string::ToString;

/// Committed Raft log coordinates `(log_index, term)`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LogPosition {
    pub log_index: u64,
    pub term: u64,
}

/// Composite `(repo, ref_name)` lookup key for [`super::RefRecord`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RefKey<'a> {
    pub repo: &'a str,
    pub ref_name: &'a str,
}

/// Composite `(repo, cob_type, object_id)` lookup key for [`super::CobRecord`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CobKey<'a> {
    pub repo: &'a str,
    pub cob_type: &'a str,
    pub object_id: &'a str,
}

impl super::RepositoryStateMachine {
    /// Returns `true` if `ancestor` is reachable from `descendant` via `commit_parents`.
    #[must_use]
    pub fn is_ancestor(
        &self,
        ancestor: &crate::model::ContentDigest,
        descendant: &crate::model::ContentDigest,
    ) -> bool {
        if ancestor == descendant {
            return true;
        }
        debug_assert_ne!(ancestor, descendant);
        let mut visited = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![descendant.clone()];
        let mut steps = 0usize;
        while let Some(current) = stack.pop() {
            if steps >= super::MAX_ANCESTRY_WALK_STEPS {
                return false;
            }
            steps = steps.saturating_add(1);
            if !visited.insert(current.clone()) {
                continue;
            }
            if let Some(parents) = self.commit_parents.get(&current) {
                for parent in parents {
                    if parent == ancestor {
                        return true;
                    }
                    if !visited.contains(parent) {
                        stack.push(parent.clone());
                    }
                }
            }
        }
        debug_assert!(steps <= super::MAX_ANCESTRY_WALK_STEPS);
        false
    }

    /// Looks up a ref record by `key`.
    #[must_use]
    pub fn get_ref(&self, key: RefKey<'_>) -> Option<&super::RefRecord> {
        self.refs.get(&(key.repo.to_string(), key.ref_name.to_string()))
    }

    /// Returns the conflict-free `jj` op heads set for `repo`.
    #[must_use]
    pub fn jj_op_heads(&self, repo: &str) -> alloc::collections::BTreeSet<crate::model::ContentDigest> {
        self.jj_ops.get(repo).map(|state| state.op_heads.clone()).unwrap_or_default()
    }

    /// Looks up a COB record by `key`.
    #[must_use]
    pub fn get_cob(&self, key: CobKey<'_>) -> Option<&super::CobRecord> {
        self.cobs.get(&(key.repo.to_string(), key.cob_type.to_string(), key.object_id.to_string()))
    }

    /// Lists all COBs for `repo` (optionally filtered by `cob_type`).
    #[must_use]
    pub fn list_cobs(&self, repo: &str, cob_type: Option<&str>) -> alloc::vec::Vec<&super::CobRecord> {
        self.cobs
            .values()
            .filter(|rec| rec.repo == repo && cob_type.is_none_or(|t| rec.cob_type == t))
            .collect()
    }

    /// Returns all known content-addressed object digests referenced by this state machine.
    #[must_use]
    pub fn known_object_digests(&self) -> alloc::collections::BTreeSet<crate::model::ContentDigest> {
        let mut all = self.known_objects.clone();
        for rec in self.refs.values() {
            all.insert(rec.commit_digest.clone());
        }
        for (commit, tree) in &self.commit_trees {
            all.insert(commit.clone());
            all.insert(tree.clone());
        }
        for log in self.jj_ops.values() {
            for op in log.operations.values() {
                all.insert(op.view_digest.clone());
                all.insert(op.working_copy_commit.clone());
            }
        }
        for cob in self.cobs.values() {
            all.insert(cob.payload_digest.clone());
        }
        debug_assert!(all.len() >= self.known_objects.len());
        debug_assert!(all.len() >= self.commit_trees.len());
        all
    }

    /// Computes bidirectional set-reconciliation missing object deltas against `remote_digests`.
    #[must_use]
    pub fn compute_missing_objects(
        &self,
        remote_digests: &alloc::collections::BTreeSet<crate::model::ContentDigest>,
    ) -> super::MissingObjectsDelta {
        let local = self.known_object_digests();
        let missing_locally = remote_digests.difference(&local).cloned().collect();
        let missing_remotely = local.difference(remote_digests).cloned().collect();
        super::MissingObjectsDelta {
            missing_locally,
            missing_remotely,
        }
    }
}

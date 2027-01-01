//! Commit, object, and reference transition handlers for [`crate::engine::VcsStateMachine`].

pub(in crate::engine) struct BootstrapImportInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub commit_digest: crate::model::VcsDigest,
    pub git_oid: alloc::string::String,
}

pub(in crate::engine) struct RefAdvanceInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub expected_old: Option<crate::model::VcsDigest>,
    pub new_commit: crate::model::VcsDigest,
    pub proof_bundle: Option<crate::engine::ProofCarryingMergeBundle>,
    pub is_force_allowed: bool,
    pub touched_paths: alloc::vec::Vec<alloc::string::String>,
}

impl crate::engine::VcsStateMachine {
    pub(in crate::engine) fn apply_register_commit(
        &mut self,
        commit: crate::model::VcsCommit,
    ) -> Result<crate::engine::VcsApplyOutcome, crate::engine::VcsStateError> {
        commit.verify()?;
        let commit_digest = commit.commit_digest.clone();
        self.known_objects.insert(commit_digest.clone());
        self.known_objects.insert(commit.tree_digest.clone());
        self.commit_parents.insert(commit_digest.clone(), commit.parents);
        self.commit_trees.insert(commit_digest.clone(), commit.tree_digest);
        Ok(crate::engine::VcsApplyOutcome::CommitRegistered { commit_digest })
    }

    pub(in crate::engine) fn apply_register_objects(
        &mut self,
        digests: alloc::vec::Vec<crate::model::VcsDigest>,
    ) -> crate::engine::VcsApplyOutcome {
        let count = digests.len();
        for digest in digests {
            self.known_objects.insert(digest);
        }
        crate::engine::VcsApplyOutcome::ObjectsRegistered { count }
    }

    pub(in crate::engine) fn apply_bootstrap_import_ref(
        &mut self,
        log_index: u64,
        term: u64,
        input: BootstrapImportInput,
    ) -> Result<crate::engine::VcsApplyOutcome, crate::engine::VcsStateError> {
        let BootstrapImportInput {
            repo,
            ref_name,
            commit_digest,
            git_oid,
        } = input;
        crate::model::validate_repo_name(&repo)?;
        crate::model::validate_ref_name(&ref_name)?;
        crate::model::validate_git_oid(&git_oid)?;
        let key = (repo.clone(), ref_name.clone());
        if let Some(existing) = self.refs.get(&key) {
            return Err(crate::engine::VcsStateError::RefAlreadyExists {
                repo,
                ref_name,
                existing_commit: existing.commit_digest.clone(),
            });
        }
        self.known_objects.insert(commit_digest.clone());
        self.refs.insert(key, crate::engine::RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: commit_digest.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: None,
        });
        Ok(crate::engine::VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: None,
            new_commit: commit_digest,
        })
    }

    pub(in crate::engine) fn apply_advance_ref(
        &mut self,
        log_index: u64,
        term: u64,
        input: RefAdvanceInput,
    ) -> Result<crate::engine::VcsApplyOutcome, crate::engine::VcsStateError> {
        let RefAdvanceInput {
            repo,
            ref_name,
            expected_old,
            new_commit,
            proof_bundle,
            is_force_allowed,
            touched_paths,
        } = input;
        crate::model::validate_repo_name(&repo)?;
        crate::model::validate_ref_name(&ref_name)?;
        for path in &touched_paths {
            crate::model::validate_relative_path(path)?;
        }

        let key = (repo.clone(), ref_name.clone());
        let actual_old = self.refs.get(&key).map(|rec| rec.commit_digest.clone());
        if actual_old != expected_old {
            return Err(crate::engine::VcsStateError::CasMismatch {
                repo,
                ref_name,
                expected: expected_old,
                actual: actual_old,
            });
        }

        let is_protected = self.policy.is_protected_ref(&ref_name);
        if is_protected {
            self.policy.validate_proof_bundle(&repo, &ref_name, proof_bundle.as_ref(), &touched_paths)?;
        }

        let is_non_ff_forbidden = is_protected || !is_force_allowed;
        if let Some(old_commit) = &actual_old {
            let is_non_fast_forward = old_commit != &new_commit && !self.is_ancestor(old_commit, &new_commit);
            if is_non_fast_forward && is_non_ff_forbidden {
                return Err(crate::engine::VcsStateError::NonFastForward {
                    repo,
                    ref_name,
                    old_commit: old_commit.clone(),
                    new_commit,
                });
            }
        }

        self.known_objects.insert(new_commit.clone());
        self.refs.insert(key, crate::engine::RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: new_commit.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: proof_bundle,
        });
        Ok(crate::engine::VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: actual_old,
            new_commit,
        })
    }
}

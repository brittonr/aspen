//! Commit, object, ref, Jujutsu op-log, and COB transition handlers for [`super::VcsStateMachine`].

use alloc::string::ToString;

pub(super) struct BootstrapImportInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub commit_digest: crate::model::VcsDigest,
    pub git_oid: alloc::string::String,
}

pub(super) struct RefAdvanceInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub expected_old: Option<crate::model::VcsDigest>,
    pub new_commit: crate::model::VcsDigest,
    pub proof_bundle: Option<super::ProofCarryingMergeBundle>,
    pub is_force_allowed: bool,
    pub touched_paths: alloc::vec::Vec<alloc::string::String>,
}

pub(super) struct JjOpAppendInput {
    pub repo: alloc::string::String,
    pub op_id: crate::model::VcsDigest,
    pub parent_ops: alloc::vec::Vec<crate::model::VcsDigest>,
    pub view_digest: crate::model::VcsDigest,
    pub working_copy_commit: crate::model::VcsDigest,
    pub origin_node: alloc::string::String,
}

pub(super) struct CobUpsertInput {
    pub repo: alloc::string::String,
    pub cob_type: alloc::string::String,
    pub object_id: alloc::string::String,
    pub actor_id: alloc::string::String,
    pub expected_epoch: u64,
    pub payload_digest: crate::model::VcsDigest,
    pub payload_json: alloc::string::String,
}

impl super::VcsStateMachine {
    pub(super) fn apply_register_commit(
        &mut self,
        commit: crate::model::VcsCommit,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        commit.verify()?;
        let commit_digest = commit.commit_digest.clone();
        self.known_objects.insert(commit_digest.clone());
        self.known_objects.insert(commit.tree_digest.clone());
        self.commit_parents.insert(commit_digest.clone(), commit.parents);
        self.commit_trees.insert(commit_digest.clone(), commit.tree_digest);
        Ok(super::VcsApplyOutcome::CommitRegistered { commit_digest })
    }

    pub(super) fn apply_register_objects(
        &mut self,
        digests: alloc::vec::Vec<crate::model::VcsDigest>,
    ) -> super::VcsApplyOutcome {
        let count = digests.len();
        for digest in digests {
            self.known_objects.insert(digest);
        }
        super::VcsApplyOutcome::ObjectsRegistered { count }
    }

    pub(super) fn apply_bootstrap_import_ref(
        &mut self,
        log_index: u64,
        term: u64,
        input: BootstrapImportInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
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
            return Err(super::VcsStateError::RefAlreadyExists {
                repo,
                ref_name,
                existing_commit: existing.commit_digest.clone(),
            });
        }
        self.known_objects.insert(commit_digest.clone());
        self.refs.insert(key, super::RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: commit_digest.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: None,
        });
        Ok(super::VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: None,
            new_commit: commit_digest,
        })
    }

    pub(super) fn apply_advance_ref(
        &mut self,
        log_index: u64,
        term: u64,
        input: RefAdvanceInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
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
            return Err(super::VcsStateError::CasMismatch {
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

        if let Some(old_commit) = &actual_old
            && old_commit != &new_commit
            && !self.is_ancestor(old_commit, &new_commit)
            && (is_protected || !is_force_allowed)
        {
            return Err(super::VcsStateError::NonFastForward {
                repo,
                ref_name,
                old_commit: old_commit.clone(),
                new_commit,
            });
        }

        self.known_objects.insert(new_commit.clone());
        self.refs.insert(key, super::RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: new_commit.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: proof_bundle,
        });
        Ok(super::VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: actual_old,
            new_commit,
        })
    }

    pub(super) fn apply_append_jj_op(
        &mut self,
        log_index: u64,
        term: u64,
        input: JjOpAppendInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        let JjOpAppendInput {
            repo,
            op_id,
            parent_ops,
            view_digest,
            working_copy_commit,
            origin_node,
        } = input;
        crate::model::validate_repo_name(&repo)?;
        crate::model::validate_identifier("origin_node", &origin_node)?;
        if parent_ops.contains(&op_id) {
            return Err(super::VcsStateError::SelfParentJjOp { repo, op_id });
        }

        let log_state = self.jj_ops.entry(repo.clone()).or_default();
        if let Some(existing) = log_state.operations.get(&op_id) {
            if existing.parent_ops == parent_ops
                && existing.view_digest == view_digest
                && existing.working_copy_commit == working_copy_commit
                && existing.origin_node == origin_node
            {
                return Ok(super::VcsApplyOutcome::JjOpAppended {
                    repo,
                    op_id,
                    op_heads: log_state.op_heads.clone(),
                });
            }
            return Err(super::VcsStateError::ConflictingJjOpId { repo, op_id });
        }

        for parent in &parent_ops {
            log_state.referenced_as_parent.insert(parent.clone());
            log_state.op_heads.remove(parent);
        }
        if !log_state.referenced_as_parent.contains(&op_id) {
            log_state.op_heads.insert(op_id.clone());
        }

        self.known_objects.insert(view_digest.clone());
        self.known_objects.insert(working_copy_commit.clone());

        let op = super::JjOperation {
            repo: repo.clone(),
            op_id: op_id.clone(),
            parent_ops,
            view_digest,
            working_copy_commit,
            origin_node,
            log_index,
            term,
        };
        log_state.operations.insert(op_id.clone(), op);
        let op_heads = log_state.op_heads.clone();

        Ok(super::VcsApplyOutcome::JjOpAppended { repo, op_id, op_heads })
    }

    pub(super) fn apply_upsert_cob(
        &mut self,
        log_index: u64,
        term: u64,
        input: CobUpsertInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        let CobUpsertInput {
            repo,
            cob_type,
            object_id,
            actor_id,
            expected_epoch,
            payload_digest,
            payload_json,
        } = input;
        crate::model::validate_repo_name(&repo)?;
        crate::model::validate_identifier("cob_type", &cob_type)?;
        crate::model::validate_identifier("object_id", &object_id)?;
        crate::model::validate_identifier("actor_id", &actor_id)?;

        if payload_json.len() > super::MAX_COB_PAYLOAD_BYTES {
            return Err(super::VcsStateError::Model(crate::model::VcsModelError::PayloadTooLarge {
                kind: "cob_payload_json".to_string(),
                actual: payload_json.len(),
                max: super::MAX_COB_PAYLOAD_BYTES,
            }));
        }
        let actual_digest = crate::model::VcsDigest::of_bytes(payload_json.as_bytes());
        if actual_digest != payload_digest {
            return Err(super::VcsStateError::CobPayloadDigestMismatch {
                expected: payload_digest,
                actual: actual_digest,
            });
        }
        // Validate that payload_json is well-formed JSON.
        let _: serde_json::Value = serde_json::from_str(&payload_json).map_err(|err| {
            super::VcsStateError::Model(crate::model::VcsModelError::Serialization {
                message: alloc::format!("invalid COB JSON payload: {err}"),
            })
        })?;

        let key = (repo.clone(), cob_type.clone(), object_id.clone());
        let current_epoch = self.cobs.get(&key).map_or(0, |rec| rec.epoch);
        if current_epoch != expected_epoch {
            return Err(super::VcsStateError::CobEpochMismatch {
                repo,
                cob_type,
                object_id,
                expected: expected_epoch,
                actual: current_epoch,
            });
        }
        let new_epoch = current_epoch.checked_add(1).ok_or_else(|| super::VcsStateError::ArithmeticOverflow {
            field: "cob_epoch".to_string(),
        })?;

        self.known_objects.insert(payload_digest.clone());
        self.cobs.insert(key, super::CobRecord {
            repo: repo.clone(),
            cob_type: cob_type.clone(),
            object_id: object_id.clone(),
            epoch: new_epoch,
            actor_id,
            payload_digest,
            payload_json,
            updated_log_index: log_index,
            updated_term: term,
        });
        Ok(super::VcsApplyOutcome::CobUpserted {
            repo,
            cob_type,
            object_id,
            new_epoch,
        })
    }
}

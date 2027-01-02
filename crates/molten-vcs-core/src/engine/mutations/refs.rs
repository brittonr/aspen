//! Commit, object, and reference transition handlers for [`crate::engine::RepositoryStateMachine`].

pub(in crate::engine) struct BootstrapImportInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub commit_digest: crate::model::ContentDigest,
    pub git_oid: alloc::string::String,
}

pub(in crate::engine) struct RefAdvanceInput {
    pub repo: alloc::string::String,
    pub ref_name: alloc::string::String,
    pub expected_old: Option<crate::model::ContentDigest>,
    pub new_commit: crate::model::ContentDigest,
    pub proof_bundle: Option<crate::engine::ProofCarryingMergeBundle>,
    pub is_force_allowed: bool,
    pub touched_paths: alloc::vec::Vec<alloc::string::String>,
}

pub(in crate::engine) fn register_commit(
    machine: &mut crate::engine::RepositoryStateMachine,
    commit: crate::model::CommitRecord,
) -> Result<crate::engine::ApplyOutcome, crate::engine::StateError> {
    commit.verify()?;
    let commit_digest = commit.commit_digest.clone();
    machine.known_objects.insert(commit_digest.clone());
    machine.known_objects.insert(commit.tree_digest.clone());
    machine.commit_parents.insert(commit_digest.clone(), commit.parents);
    machine.commit_trees.insert(commit_digest.clone(), commit.tree_digest);
    Ok(crate::engine::ApplyOutcome::CommitRegistered { commit_digest })
}

pub(in crate::engine) fn register_objects(
    machine: &mut crate::engine::RepositoryStateMachine,
    digests: alloc::vec::Vec<crate::model::ContentDigest>,
) -> crate::engine::ApplyOutcome {
    let count = digests.len();
    for digest in digests {
        machine.known_objects.insert(digest);
    }
    crate::engine::ApplyOutcome::ObjectsRegistered { count }
}

pub(in crate::engine) fn bootstrap_import_ref(
    machine: &mut crate::engine::RepositoryStateMachine,
    pos: crate::engine::LogPosition,
    input: BootstrapImportInput,
) -> Result<crate::engine::ApplyOutcome, crate::engine::StateError> {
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
    if let Some(existing) = machine.refs.get(&key) {
        return Err(crate::engine::StateError::RefAlreadyExists {
            repo,
            ref_name,
            existing_commit: existing.commit_digest.clone(),
        });
    }
    machine.known_objects.insert(commit_digest.clone());
    machine.refs.insert(key.clone(), crate::engine::RefRecord {
        repo: repo.clone(),
        ref_name: ref_name.clone(),
        commit_digest: commit_digest.clone(),
        updated_log_index: pos.log_index,
        updated_term: pos.term,
        last_proof: None,
    });
    debug_assert!(machine.refs.contains_key(&key));
    debug_assert!(machine.known_objects.contains(&commit_digest));
    Ok(crate::engine::ApplyOutcome::RefAdvanced {
        repo,
        ref_name,
        old_commit: None,
        new_commit: commit_digest,
    })
}

fn validate_ref_advance_input(input: &RefAdvanceInput) -> Result<(), crate::engine::StateError> {
    crate::model::validate_repo_name(&input.repo)?;
    crate::model::validate_ref_name(&input.ref_name)?;
    for path in &input.touched_paths {
        crate::model::validate_relative_path(path)?;
    }
    Ok(())
}

pub(in crate::engine) fn advance_ref(
    machine: &mut crate::engine::RepositoryStateMachine,
    pos: crate::engine::LogPosition,
    input: RefAdvanceInput,
) -> Result<crate::engine::ApplyOutcome, crate::engine::StateError> {
    validate_ref_advance_input(&input)?;
    let RefAdvanceInput {
        repo,
        ref_name,
        expected_old,
        new_commit,
        proof_bundle,
        is_force_allowed,
        touched_paths,
    } = input;

    let key = (repo.clone(), ref_name.clone());
    let actual_old = machine.refs.get(&key).map(|rec| rec.commit_digest.clone());
    if actual_old != expected_old {
        return Err(crate::engine::StateError::CasMismatch {
            repo,
            ref_name,
            expected: expected_old,
            actual: actual_old,
        });
    }

    let is_protected = machine.policy.is_protected_ref(&ref_name);
    if is_protected {
        machine.policy.validate_proof_bundle(
            crate::engine::RefKey {
                repo: &repo,
                ref_name: &ref_name,
            },
            proof_bundle.as_ref(),
            &touched_paths,
        )?;
    }

    let is_non_ff_forbidden = is_protected || !is_force_allowed;
    if let Some(old_commit) = &actual_old {
        let is_non_fast_forward = old_commit != &new_commit && !machine.is_ancestor(old_commit, &new_commit);
        if is_non_fast_forward && is_non_ff_forbidden {
            return Err(crate::engine::StateError::NonFastForward {
                repo,
                ref_name,
                old_commit: old_commit.clone(),
                new_commit,
            });
        }
    }

    machine.known_objects.insert(new_commit.clone());
    machine.refs.insert(key.clone(), crate::engine::RefRecord {
        repo: repo.clone(),
        ref_name: ref_name.clone(),
        commit_digest: new_commit.clone(),
        updated_log_index: pos.log_index,
        updated_term: pos.term,
        last_proof: proof_bundle,
    });
    debug_assert!(machine.refs.contains_key(&key));
    debug_assert!(machine.known_objects.contains(&new_commit));
    Ok(crate::engine::ApplyOutcome::RefAdvanced {
        repo,
        ref_name,
        old_commit: actual_old,
        new_commit,
    })
}

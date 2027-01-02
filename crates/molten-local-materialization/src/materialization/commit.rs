use super::*;

impl Root {
    pub(in crate::materialization) fn commit_inner(
        &self,
        plan: &Plan,
        staged: &Staged,
        fail_after_publications: Option<usize>,
    ) -> molten_node_host::error::Result<Receipt> {
        // r[impl molten.filesystem_materialization.commit]
        validate_plan(plan)?;
        if !std::sync::Arc::ptr_eq(&self.inner, &staged.root) {
            return Err(invalid("staged materialization belongs to a different destination root"));
        }
        if staged.plan_ref != plan.plan_ref {
            return Err(invalid("staged materialization plan identity is stale or mismatched"));
        }
        self.preflight_publication(plan)?;
        let created_final_directories = self.prepare_publication_directories(plan, staged)?;
        let states = self.publish_all_members(plan, staged, &created_final_directories, fail_after_publications)?;
        if let Err(error) = verify_published_members(&self.inner.dir, plan) {
            return Err(rollback_failure(&self.inner.dir, &states, &created_final_directories, error));
        }
        target::remove_tree_if_present(&self.inner.dir, &staged.stage_path)?;
        build_receipt(plan)
    }

    fn prepare_publication_directories(
        &self,
        plan: &Plan,
        staged: &Staged,
    ) -> molten_node_host::error::Result<Vec<std::path::PathBuf>> {
        let mut created_final_directories = Vec::new();
        for member in &plan.members {
            if let Err(error) = create_directory_tree_recording(
                &self.inner.dir,
                member.logical_path.as_path().parent(),
                &mut created_final_directories,
            ) {
                return Err(setup_failure(&self.inner.dir, &created_final_directories, error));
            }
            let backup_path = staged.stage_path.join(STAGING_BACKUP_DIRECTORY).join(member.logical_path.as_path());
            if let Err(error) = create_directory_tree(&self.inner.dir, backup_path.parent()) {
                return Err(setup_failure(&self.inner.dir, &created_final_directories, error));
            }
        }
        Ok(created_final_directories)
    }

    fn publish_all_members(
        &self,
        plan: &Plan,
        staged: &Staged,
        created_final_directories: &[std::path::PathBuf],
        fail_after_publications: Option<usize>,
    ) -> molten_node_host::error::Result<Vec<PublicationState>> {
        let mut states = Vec::with_capacity(plan.members.len());
        for member in &plan.members {
            let state =
                self.publish_single_member(plan.replacement, staged, member, &states, created_final_directories)?;
            states.push(state);
            let staged_file = staged.stage_path.join(STAGING_TREE_DIRECTORY).join(member.logical_path.as_path());
            if let Err(error) = self.inner.dir.remove_file(&staged_file) {
                return Err(rollback_failure(
                    &self.inner.dir,
                    &states,
                    created_final_directories,
                    molten_node_host::error::Failure::from(error),
                ));
            }
            if fail_after_publications.is_some_and(|limit| states.len() == limit) {
                return Err(rollback_failure(
                    &self.inner.dir,
                    &states,
                    created_final_directories,
                    invalid("injected materialization publication failure"),
                ));
            }
        }
        debug_assert_eq!(states.len(), plan.members.len());
        debug_assert!(states.iter().all(|state| state.published));
        Ok(states)
    }

    fn publish_single_member(
        &self,
        replacement: ReplacementPolicy,
        staged: &Staged,
        member: &Member,
        states: &[PublicationState],
        created_final_directories: &[std::path::PathBuf],
    ) -> molten_node_host::error::Result<PublicationState> {
        let final_path = member.logical_path.as_path().to_path_buf();
        let backup_path = staged.stage_path.join(STAGING_BACKUP_DIRECTORY).join(member.logical_path.as_path());
        let mut state = PublicationState {
            final_path: final_path.clone(),
            backup_path: None,
            published: false,
        };
        let existing = entry_kind(&self.inner.dir, &final_path)
            .map_err(|error| publication_failure(&self.inner.dir, &state, states, created_final_directories, error))?;
        self.prepare_member_replacement(replacement, existing, &final_path, backup_path, &mut state)
            .map_err(|error| publication_failure(&self.inner.dir, &state, states, created_final_directories, error))?;
        let staged_file = staged.stage_path.join(STAGING_TREE_DIRECTORY).join(member.logical_path.as_path());
        if let Err(error) = self.inner.dir.hard_link(&staged_file, &self.inner.dir, &final_path) {
            return Err(publication_failure(
                &self.inner.dir,
                &state,
                states,
                created_final_directories,
                molten_node_host::error::Failure::from(error),
            ));
        }
        state.published = true;
        debug_assert!(state.published);
        debug_assert_eq!(state.final_path, final_path);
        Ok(state)
    }

    fn prepare_member_replacement(
        &self,
        replacement: ReplacementPolicy,
        existing: Option<MemberKind>,
        final_path: &std::path::Path,
        backup_path: std::path::PathBuf,
        state: &mut PublicationState,
    ) -> molten_node_host::error::Result<()> {
        match (replacement, existing) {
            (ReplacementPolicy::NoReplace | ReplacementPolicy::ReplaceRegularFiles, None) => Ok(()),
            (ReplacementPolicy::NoReplace, Some(_)) => {
                Err(invalid("no-replace materialization target appeared during publication"))
            }
            (ReplacementPolicy::ReplaceRegularFiles, Some(MemberKind::RegularFile)) => {
                self.inner
                    .dir
                    .rename(final_path, &self.inner.dir, &backup_path)
                    .map_err(molten_node_host::error::Failure::from)?;
                state.backup_path = Some(backup_path);
                Ok(())
            }
            (ReplacementPolicy::ReplaceRegularFiles, Some(_)) => {
                Err(invalid("replacement target changed to a link or special entry during publication"))
            }
        }
    }
}

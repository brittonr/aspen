use super::*;
pub(in crate::materialization) struct RootInner {
    pub(in crate::materialization) dir: cap_std::fs::Dir,
}

pub struct Root {
    pub(in crate::materialization) inner: std::sync::Arc<RootInner>,
}

impl std::fmt::Debug for Root {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("MaterializationRoot").finish_non_exhaustive()
    }
}

impl Root {
    pub fn open(destination: &std::path::Path) -> molten_node_host::error::Result<Self> {
        // r[impl molten.filesystem_materialization.root]
        match std::fs::symlink_metadata(destination) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(invalid("materialization destination must be a real directory"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir_all(destination).map_err(molten_node_host::error::Failure::from)?;
            }
            Err(error) => return Err(molten_node_host::error::Failure::from(error)),
        }
        let dir = cap_std::fs::Dir::open_ambient_dir(destination, cap_std::ambient_authority())
            .map_err(molten_node_host::error::Failure::from)?;
        Ok(Self::from_dir(dir))
    }

    pub fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self {
            inner: std::sync::Arc::new(RootInner { dir }),
        }
    }

    pub fn stage(&self, plan: &Plan, payloads: &[Payload]) -> molten_node_host::error::Result<Staged> {
        validate_plan(plan)?;
        let payload_map = validate_payloads(plan, payloads)?;
        let stage_path = stage_path(plan)?;
        let stage_result = self.stage_inner(plan, &payload_map, &stage_path);
        if let Err(error) = stage_result {
            let cleanup_result = remove_tree_if_present(&self.inner.dir, &stage_path);
            return match cleanup_result {
                Ok(()) => Err(error),
                Err(cleanup_error) => Err(invalid(format!(
                    "materialization stage failed: {error}; stage cleanup failed: {cleanup_error}"
                ))),
            };
        }
        debug_assert_eq!(payload_map.len(), plan.members.len());
        debug_assert!(!stage_path.as_os_str().is_empty());
        Ok(Staged {
            root: std::sync::Arc::clone(&self.inner),
            plan_ref: plan.plan_ref.clone(),
            stage_path,
        })
    }

    pub fn commit(&self, plan: &Plan, staged: &Staged) -> molten_node_host::error::Result<Receipt> {
        self.commit_inner(plan, staged, None)
    }

    pub fn abort(&self, staged: &Staged) -> molten_node_host::error::Result<()> {
        if !std::sync::Arc::ptr_eq(&self.inner, &staged.root) {
            return Err(invalid("cannot abort a stage owned by another materialization root"));
        }
        remove_tree_if_present(&self.inner.dir, &staged.stage_path)
    }

    pub fn materialize(&self, plan: &Plan, payloads: &[Payload]) -> molten_node_host::error::Result<Receipt> {
        let staged = self.stage(plan, payloads)?;
        match self.commit(plan, &staged) {
            Ok(receipt) => Ok(receipt),
            Err(error) => {
                let abort_result = self.abort(&staged);
                match abort_result {
                    Ok(()) => Err(error),
                    Err(abort_error) => Err(invalid(format!(
                        "materialization commit failed: {error}; stage quarantine cleanup failed: {abort_error}"
                    ))),
                }
            }
        }
    }

    pub fn read(&self, path: &Path) -> molten_node_host::error::Result<Vec<u8>> {
        read_regular_file_bounded(&self.inner.dir, path.as_path(), DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES)
    }

    fn stage_inner(
        &self,
        plan: &Plan,
        payloads: &std::collections::BTreeMap<Path, &[u8]>,
        stage_path: &std::path::Path,
    ) -> molten_node_host::error::Result<()> {
        create_staging_root(&self.inner.dir, stage_path)?;
        for member in &plan.members {
            let bytes = payloads
                .get(&member.logical_path)
                .ok_or_else(|| invalid("materialization payload disappeared after validation"))?;
            let staged_path = stage_path.join(STAGING_TREE_DIRECTORY).join(member.logical_path.as_path());
            create_directory_tree(&self.inner.dir, staged_path.parent())?;
            write_create_new(&self.inner.dir, &staged_path, bytes)?;
            verify_member_bytes(member, &self.inner.dir, &staged_path)?;
        }
        Ok(())
    }

    pub(in crate::materialization) fn preflight_publication(&self, plan: &Plan) -> molten_node_host::error::Result<()> {
        for member in &plan.members {
            let final_path = member.logical_path.as_path();
            ensure_no_symlink_components(&self.inner.dir, final_path.parent())?;
            match entry_kind(&self.inner.dir, final_path)? {
                None => {}
                Some(MemberKind::RegularFile) if plan.replacement == ReplacementPolicy::ReplaceRegularFiles => {}
                Some(kind) if plan.replacement == ReplacementPolicy::ReplaceRegularFiles => {
                    return Err(invalid(format!(
                        "materialization replacement target {} has unsupported kind {}",
                        member.logical_path.as_str(),
                        kind.as_str()
                    )));
                }
                Some(_) => {
                    return Err(invalid(format!(
                        "materialization no-replace target already exists: {}",
                        member.logical_path.as_str()
                    )));
                }
            }
        }
        debug_assert!(!plan.members.is_empty());
        debug_assert!(plan.total_bytes <= HARD_MAX_MATERIALIZATION_TOTAL_BYTES);
        Ok(())
    }
}

pub struct Staged {
    pub(in crate::materialization) root: std::sync::Arc<RootInner>,
    pub(in crate::materialization) plan_ref: String,
    pub(in crate::materialization) stage_path: std::path::PathBuf,
}

impl std::fmt::Debug for Staged {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StagedMaterialization")
            .field("plan_ref", &self.plan_ref)
            .finish_non_exhaustive()
    }
}

pub fn materialize_path(
    destination: &std::path::Path,
    policy: &Policy,
    payloads: &[Payload],
) -> molten_node_host::error::Result<Receipt> {
    let plan = plan_payloads(policy, payloads)?;
    let root = Root::open(destination)?;
    root.materialize(&plan, payloads)
}

pub(in crate::materialization) fn stage_path(plan: &Plan) -> molten_node_host::error::Result<std::path::PathBuf> {
    let token = plan
        .plan_ref
        .strip_prefix("blake3:")
        .ok_or_else(|| invalid("materialization plan ref is not BLAKE3"))?;
    Ok(std::path::Path::new(STAGING_DIRECTORY).join(token))
}

pub(in crate::materialization) fn remove_tree_if_present(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> molten_node_host::error::Result<()> {
    match entry_kind(dir, path)? {
        None => Ok(()),
        Some(MemberKind::Directory) => dir.remove_dir_all(path).map_err(molten_node_host::error::Failure::from),
        Some(_) => Err(invalid("materialization stage path is not a real directory")),
    }
}

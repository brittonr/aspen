use super::sandbox::*;

#[derive(Clone)]
pub(crate) struct ChildProcessPlan {
    pub(super) diagnostic_path: std::path::PathBuf,
    pub(super) logical_root: String,
}

impl ChildProcessPlan {
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.diagnostic_path
    }

    pub(crate) fn logical_root(&self) -> &str {
        &self.logical_root
    }
}

impl std::fmt::Debug for ChildProcessPlan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChildProcessPlan")
            .field("logical_root", &self.logical_root)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub(crate) struct ProcessWorkspace {
    _workspace: Workspace,
    plan: ChildProcessPlan,
}

impl ProcessWorkspace {
    pub(crate) fn new(logical_label: &str) -> FixtureResult<Self> {
        let workspace = Workspace::new(logical_label)?;
        let state = workspace.state()?;
        let plan = workspace.process_bridge().plan(&state)?;
        Ok(Self {
            _workspace: workspace,
            plan,
        })
    }

    pub(crate) fn logical_root(&self) -> &str {
        self.plan.logical_root()
    }
}

impl std::fmt::Debug for ProcessWorkspace {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProcessWorkspace")
            .field("logical_root", &self.plan.logical_root)
            .finish_non_exhaustive()
    }
}

impl std::ops::Deref for ProcessWorkspace {
    type Target = std::path::Path;

    fn deref(&self) -> &Self::Target {
        self.plan.path()
    }
}

impl AsRef<std::path::Path> for ProcessWorkspace {
    fn as_ref(&self) -> &std::path::Path {
        self.plan.path()
    }
}

pub(crate) fn process_workspace(logical_label: &str) -> FixtureResult<ProcessWorkspace> {
    ProcessWorkspace::new(logical_label)
}

pub(crate) fn cleanup_stale_temp_dirs() {
    // Compatibility no-op for suites not yet migrated. Broad ambient-prefix cleanup is
    // intentionally removed.
}

impl AsRef<std::ffi::OsStr> for ProcessWorkspace {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.plan.path().as_os_str()
    }
}

pub(crate) struct AdversarialSetup<'a> {
    pub(super) workspace: &'a Workspace,
}

impl AdversarialSetup<'_> {
    pub(crate) fn corrupt<R: WorkspaceRoleMarker>(
        &self,
        target: &Root<R>,
        path: &WorkspacePath,
        bytes: &[u8],
    ) -> FixtureResult<()> {
        ensure_workspace_owns_root(self.workspace, target)?;
        target.write(path, bytes)
    }

    pub(crate) fn remove<R: WorkspaceRoleMarker>(&self, target: &Root<R>, path: &WorkspacePath) -> FixtureResult<()> {
        ensure_workspace_owns_root(self.workspace, target)?;
        target.dir.remove_file(path.as_path())
    }

    pub(crate) fn replace<R: WorkspaceRoleMarker>(
        &self,
        target: &Root<R>,
        path: &WorkspacePath,
        bytes: &[u8],
    ) -> FixtureResult<()> {
        ensure_workspace_owns_root(self.workspace, target)?;
        match target.dir.symlink_metadata(path.as_path()) {
            Ok(metadata) if metadata.is_dir() => target.dir.remove_dir_all(path.as_path())?,
            Ok(_) => target.dir.remove_file(path.as_path())?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        target.write(path, bytes)
    }

    #[cfg(unix)]
    pub(crate) fn set_mode<R: WorkspaceRoleMarker>(
        &self,
        target: &Root<R>,
        path: &WorkspacePath,
        mode: u32,
    ) -> FixtureResult<()> {
        use cap_std::fs::PermissionsExt;

        ensure_workspace_owns_root(self.workspace, target)?;
        target.dir.set_permissions(path.as_path(), cap_std::fs::Permissions::from_mode(mode))
    }

    #[cfg(unix)]
    pub(crate) fn symlink_to_host<R: WorkspaceRoleMarker>(
        &self,
        target: &Root<R>,
        link: &WorkspacePath,
        destination: &std::path::Path,
    ) -> FixtureResult<()> {
        ensure_workspace_owns_root(self.workspace, target)?;
        create_parent(&target.dir, link.as_path())?;
        let target_root = self.workspace.process_bridge().plan(target)?;
        std::os::unix::fs::symlink(destination, target_root.path().join(link.as_path()))
    }
}

pub(crate) fn validate_portable_evidence(fields: &[&str], diagnostic_paths: &[&std::path::Path]) -> FixtureResult<()> {
    for field in fields {
        for diagnostic_path in diagnostic_paths {
            let rendered = diagnostic_path.to_string_lossy();
            if !rendered.is_empty() && field.contains(rendered.as_ref()) {
                return Err(invalid_input("canonical test evidence contains a temporary host path"));
            }
        }
    }
    Ok(())
}

pub(super) fn plan_artifact_export(spec: ArtifactExportSpec<'_>) -> FixtureResult<ArtifactExportPlan> {
    validate_logical_label(spec.artifact_label)?;
    Ok(ArtifactExportPlan {
        artifact_label: spec.artifact_label.to_string(),
        source: WorkspacePath::parse(spec.source)?,
        destination: WorkspacePath::parse(spec.destination)?,
    })
}

pub(super) fn ensure_workspace_owns_root<R: WorkspaceRoleMarker>(
    workspace: &Workspace,
    root: &Root<R>,
) -> FixtureResult<()> {
    if workspace.inner.workspace_id != root.inner.workspace_id {
        return Err(permission_denied("test root belongs to a different workspace"));
    }
    Ok(())
}

pub(super) fn validate_logical_label(label: &str) -> FixtureResult<()> {
    if label.is_empty() {
        return Err(invalid_input("test workspace logical label cannot be empty"));
    }
    if label.len() > MAX_WORKSPACE_LABEL_BYTES {
        return Err(invalid_input("test workspace logical label is too long"));
    }
    if !label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
        return Err(invalid_input("test workspace logical label contains unsupported characters"));
    }
    Ok(())
}

pub(super) fn validate_workspace_path(value: &str) -> FixtureResult<()> {
    if value.is_empty() {
        return Err(invalid_input("test workspace path cannot be empty"));
    }
    if value.contains('\\') || value.contains("://") {
        return Err(invalid_input("test workspace path must be a portable relative path"));
    }
    let mut component_count = 0usize;
    for component in std::path::Path::new(value).components() {
        match component {
            std::path::Component::Normal(_) => {
                component_count = component_count
                    .checked_add(1)
                    .ok_or_else(|| invalid_input("test workspace path component count overflow"))?;
                if component_count > MAX_WORKSPACE_PATH_COMPONENTS {
                    return Err(invalid_input("test workspace path has too many components"));
                }
            }
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                return Err(invalid_input("test workspace path must not escape its typed root"));
            }
        }
    }
    if component_count == 0 {
        return Err(invalid_input("test workspace path must contain a logical component"));
    }
    debug_assert!(!value.is_empty());
    debug_assert!(component_count <= MAX_WORKSPACE_PATH_COMPONENTS);
    Ok(())
}

pub(super) fn create_parent(dir: &cap_std::fs::Dir, path: &std::path::Path) -> FixtureResult<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    dir.create_dir_all(parent)
}

pub(super) fn workspace_identity(logical_label: &str, diagnostic_host_path: &std::path::Path) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(logical_label.as_bytes());
    hasher.update(&[0]);
    hasher.update(diagnostic_host_path.as_os_str().as_encoded_bytes());
    hasher.finalize()
}

#[cfg(unix)]
pub(super) fn diagnostic_host_path(dir: &cap_std::fs::Dir) -> FixtureResult<std::path::PathBuf> {
    use std::os::fd::AsRawFd;

    resolve_descriptor_bridge(std::path::Path::new("/proc/self/fd"), dir.as_raw_fd())
}

/// A missing or unreadable descriptor bridge is a host capability gap, so it is `Unsupported` like
/// a host without the bridge; every other I/O failure keeps its class.
// r[impl molten.testing.descriptor_bridge_unsupported]
#[cfg(unix)]
pub(super) fn resolve_descriptor_bridge(
    bridge_root: &std::path::Path,
    descriptor: std::os::fd::RawFd,
) -> FixtureResult<std::path::PathBuf> {
    std::fs::read_link(bridge_root.join(descriptor.to_string())).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory | std::io::ErrorKind::PermissionDenied => {
            std::io::Error::new(std::io::ErrorKind::Unsupported, format!("test descriptor bridge unavailable: {error}"))
        }
        other => {
            let _unused = other;
            error
        }
    })
}

#[cfg(not(unix))]
pub(super) fn diagnostic_host_path(_dir: &cap_std::fs::Dir) -> FixtureResult<std::path::PathBuf> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "test child-process path bridge is not implemented for this host",
    ))
}

fn invalid_input(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message)
}

fn permission_denied(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, message)
}

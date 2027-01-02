pub struct Scope {
    pub(super) root: std::sync::Arc<super::authority::Inner>,
    pub(super) kind: super::authority::NamespaceKind,
    pub(super) scope: std::path::PathBuf,
    pub(super) dir: cap_std::fs::Dir,
}

impl std::fmt::Debug for Scope {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("NodeStateNamespace").field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl Scope {
    pub fn open(kind: super::authority::NamespaceKind, path: &std::path::Path) -> crate::error::Result<Self> {
        let root = super::authority::DirectoryRoot::open(path)?;
        Self::from_dir(kind, root.try_clone_dir()?)
    }

    pub fn open_existing(kind: super::authority::NamespaceKind, path: &std::path::Path) -> crate::error::Result<Self> {
        let root = super::authority::DirectoryRoot::open_existing(path)?;
        Self::from_dir(kind, root.try_clone_dir()?)
    }

    pub fn from_dir(kind: super::authority::NamespaceKind, dir: cap_std::fs::Dir) -> crate::error::Result<Self> {
        let root_dir = dir.try_clone().map_err(crate::error::Failure::from)?;
        Ok(Self {
            root: std::sync::Arc::new(super::authority::Inner { dir: root_dir }),
            kind,
            scope: std::path::PathBuf::new(),
            dir,
        })
    }

    pub fn kind(&self) -> super::authority::NamespaceKind {
        self.kind
    }

    pub fn read(&self, path: &super::locator::RelativePath, max_bytes: u64) -> crate::error::Result<Vec<u8>> {
        super::filesystem::read_regular_file_bounded(&self.dir, path.as_path(), max_bytes)
    }

    pub fn read_to_string(&self, path: &super::locator::RelativePath, max_bytes: u64) -> crate::error::Result<String> {
        String::from_utf8(self.read(path, max_bytes)?)
            .map_err(|error| super::invalid(format!("node state file {} is not UTF-8: {error}", path.display())))
    }

    pub fn write(&self, path: &super::locator::RelativePath, bytes: &[u8]) -> crate::error::Result<()> {
        super::enumeration::validate_write_size(bytes, super::MAX_NODE_STATE_FILE_BYTES)?;
        super::filesystem::write_regular_file(&self.dir, path.as_path(), bytes)
    }

    /// Replaces a secret atomically: across a crash the file holds its previous or its new content,
    /// owner-restricted.
    pub fn write_restricted(
        &self,
        path: &super::locator::RelativePath,
        bytes: &[u8],
        unix_mode: u32,
    ) -> crate::error::Result<()> {
        super::enumeration::validate_write_size(bytes, super::MAX_NODE_SECRET_BYTES)?;
        super::publication::publish_regular_file(
            &self.dir,
            path.as_path(),
            bytes,
            Some(unix_mode),
            super::publication::Replacement::Replace,
        )
    }

    /// Exclusively locks `path` for a read-modify-write update until the returned lock drops. Every
    /// updater of the same leaf, in any process, serializes its read and its publication under it.
    // r[impl molten.runtime_spine.admission_and_capability_hardening]
    pub fn lock_update(
        &self,
        path: &super::locator::RelativePath,
    ) -> crate::error::Result<super::publication::LeafLock> {
        let (parent, leaf) = super::filesystem::open_parent(&self.dir, path.as_path(), true)?;
        let leaf_name = leaf
            .to_str()
            .ok_or_else(|| super::invalid(format!("node state update leaf {} is not UTF-8", path.display())))?;
        super::publication::exclusion::lock_leaf(&parent, super::publication::exclusion::LeafArtifact {
            leaf_name,
            kind: super::publication::UPDATE_LOCK_KIND,
        })
    }

    /// Creates a secret atomically without replacement: across a crash it is absent or whole, never
    /// partial.
    pub fn write_new_restricted(
        &self,
        path: &super::locator::RelativePath,
        bytes: &[u8],
        unix_mode: u32,
    ) -> crate::error::Result<()> {
        super::enumeration::validate_write_size(bytes, super::MAX_NODE_SECRET_BYTES)?;
        super::publication::publish_regular_file(
            &self.dir,
            path.as_path(),
            bytes,
            Some(unix_mode),
            super::publication::Replacement::NoReplace,
        )
    }

    pub fn try_exists(&self, path: &super::locator::RelativePath) -> crate::error::Result<bool> {
        super::filesystem::entry_kind_optional(&self.dir, path.as_path()).map(|kind| kind.is_some())
    }

    pub fn entry_kind(
        &self,
        path: &super::locator::RelativePath,
    ) -> crate::error::Result<Option<super::authority::EntryKind>> {
        super::filesystem::entry_kind_optional(&self.dir, path.as_path())
    }

    pub fn observe_file(
        &self,
        path: &super::locator::RelativePath,
    ) -> crate::error::Result<super::authority::FileObservation> {
        super::filesystem::observe_file(&self.dir, path.as_path())
    }

    pub fn unix_mode(&self, path: &super::locator::RelativePath) -> crate::error::Result<Option<u32>> {
        match self.observe_file(path)? {
            super::authority::FileObservation::Missing => Ok(None),
            super::authority::FileObservation::NonRegular(_) => {
                Err(super::invalid(format!("node state leaf {} must be a regular file", path.display())))
            }
            super::authority::FileObservation::Regular(file) => Ok(file.unix_mode()),
        }
    }

    pub fn remove_regular_file(&self, path: &super::locator::RelativePath) -> crate::error::Result<()> {
        super::filesystem::remove_regular_file(&self.dir, path.as_path())
    }

    pub fn create_dir_all(&self, path: &super::locator::RelativePath) -> crate::error::Result<()> {
        super::filesystem::create_dir_components(&self.dir, path.as_path())
    }

    pub fn list_entries(&self) -> crate::error::Result<Vec<Entry>> {
        super::enumeration::list_entries(&self.dir, &self.root, self.kind, &self.scope)
    }

    pub fn open_subdir(&self, path: &super::locator::RelativePath) -> crate::error::Result<Self> {
        let scope = super::locator::join_scope(&self.scope, path)?;
        super::filesystem::create_dir_components(&self.dir, path.as_path())?;
        let dir = super::filesystem::open_dir_components(&self.dir, path.as_path())?;
        Ok(Self {
            root: std::sync::Arc::clone(&self.root),
            kind: self.kind,
            scope,
            dir,
        })
    }

    /// Narrow to an existing optional child without preparing its filesystem.
    pub fn existing_subdir(&self, path: &super::locator::RelativePath) -> crate::error::Result<Option<Self>> {
        match super::filesystem::entry_kind_optional(&self.dir, path.as_path())? {
            None => return Ok(None),
            Some(super::authority::EntryKind::Directory) => {}
            Some(_) => return Err(super::invalid("supplied child namespace must be an owned directory")),
        }
        let scope = super::locator::join_scope(&self.scope, path)?;
        let dir = super::filesystem::open_dir_components(&self.dir, path.as_path())?;
        Ok(Some(Self {
            root: std::sync::Arc::clone(&self.root),
            kind: self.kind,
            scope,
            dir,
        }))
    }

    pub fn read_entry(&self, entry: &Entry, max_bytes: u64) -> crate::error::Result<Vec<u8>> {
        self.validate_entry(entry)?;
        if entry.kind != super::authority::EntryKind::RegularFile {
            return Err(super::invalid(format!("node state entry {} must be a regular file", entry.name)));
        }
        self.read(&entry.path, max_bytes)
    }

    pub fn remove_entry(&self, entry: &Entry) -> crate::error::Result<()> {
        self.validate_entry(entry)?;
        if entry.kind != super::authority::EntryKind::RegularFile {
            return Err(super::invalid(format!("node state entry {} must be a regular file", entry.name)));
        }
        self.remove_regular_file(&entry.path)
    }

    pub fn open_database_file(&self, path: &super::locator::RelativePath) -> crate::error::Result<std::fs::File> {
        super::filesystem::open_database_file(&self.dir, path.as_path())
    }

    pub(crate) fn try_clone_dir(&self) -> crate::error::Result<cap_std::fs::Dir> {
        self.dir.try_clone().map_err(crate::error::Failure::from)
    }

    fn validate_entry(&self, entry: &Entry) -> crate::error::Result<()> {
        if !std::sync::Arc::ptr_eq(&self.root, &entry.root) || self.kind != entry.namespace || self.scope != entry.scope
        {
            return Err(super::invalid(format!(
                "node state entry {} belongs to a different root or namespace view",
                entry.name
            )));
        }
        Ok(())
    }
}

pub struct Entry {
    pub(super) root: std::sync::Arc<super::authority::Inner>,
    pub(super) namespace: super::authority::NamespaceKind,
    pub(super) scope: std::path::PathBuf,
    pub name: String,
    pub path: super::locator::RelativePath,
    pub kind: super::authority::EntryKind,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NodeStateEntry")
            .field("namespace", &self.namespace)
            .field("scope", &self.scope)
            .field("name", &self.name)
            .field("path", &self.path)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

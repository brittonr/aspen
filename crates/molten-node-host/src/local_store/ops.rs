use std::io::Read;
use std::io::Write;

use cap_fs_ext::OpenOptionsFollowExt;

type Kind = super::paths::Kind;
type Locator = super::paths::Locator;
type Member = super::paths::Member;
type MemberKind = super::paths::MemberKind;
type Failure = crate::error::Failure;
type Path = std::path::Path;
type Result<T> = crate::error::Result<T>;

pub struct StorageRoot {
    kind: Kind,
    pub(super) dir: cap_std::fs::Dir,
}

impl std::fmt::Debug for StorageRoot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("LocalStoreRoot").field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl StorageRoot {
    pub fn open(kind: Kind, root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root).map_err(Failure::from)?;
        Self::open_existing(kind, root)
    }

    pub fn open_existing(kind: Kind, root: &Path) -> Result<Self> {
        let dir = cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority()).map_err(Failure::from)?;
        Ok(Self { kind, dir })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[doc(hidden)]
    pub fn try_clone_dir(&self) -> Result<cap_std::fs::Dir> {
        self.dir.try_clone().map_err(Failure::from)
    }

    pub(crate) fn from_dir(kind: Kind, dir: cap_std::fs::Dir) -> Self {
        Self { kind, dir }
    }

    pub(super) fn open_subdir(&self, kind: Kind, path: &Locator) -> Result<Self> {
        self.create_dir_all(path)?;
        let dir = self.dir.open_dir(path.as_path()).map_err(Failure::from)?;
        Ok(Self { kind, dir })
    }

    pub(super) fn share_authority_as(&self, kind: Kind) -> Result<Self> {
        let dir = self.dir.try_clone().map_err(Failure::from)?;
        Ok(Self { kind, dir })
    }

    pub fn create_dir_all(&self, path: &Locator) -> Result<()> {
        self.dir.create_dir_all(path.as_path()).map_err(Failure::from)
    }

    pub fn read(&self, path: &Locator) -> Result<Vec<u8>> {
        if self.entry_kind(path)? != MemberKind::File {
            return Err(Failure::invalid_harness(format!(
                "local store read leaf {} must be a regular file",
                path.display()
            )));
        }
        let mut options = cap_std::fs::OpenOptions::new();
        options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = self.dir.open_with(path.as_path(), &options).map_err(Failure::from)?;
        if !file.metadata().map_err(Failure::from)?.is_file() {
            return Err(Failure::invalid_harness(format!(
                "local store read leaf {} changed away from a regular file",
                path.display()
            )));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(Failure::from)?;
        debug_assert!(!path.as_path().as_os_str().is_empty());
        debug_assert!(file.metadata().is_ok_and(|meta| meta.is_file()));
        Ok(bytes)
    }

    pub fn read_to_string(&self, path: &Locator) -> Result<String> {
        String::from_utf8(self.read(path)?).map_err(|error| {
            Failure::invalid_harness(format!("local store file {} is not UTF-8: {error}", path.display()))
        })
    }

    pub fn write(&self, path: &Locator, contents: &[u8]) -> Result<()> {
        if let Some(parent) = path.as_path().parent()
            && !parent.as_os_str().is_empty()
        {
            let parent_path = Locator {
                relative: parent.to_path_buf(),
            };
            self.create_dir_all(&parent_path)?;
        }
        match self.entry_kind_optional(path)? {
            Some(MemberKind::File) | None => {}
            Some(kind) => {
                return Err(Failure::invalid_harness(format!(
                    "local store write leaf {} must be a regular file, got {kind:?}",
                    path.display()
                )));
            }
        }
        let mut options = cap_std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = self.dir.open_with(path.as_path(), &options).map_err(Failure::from)?;
        if !file.metadata().map_err(Failure::from)?.is_file() {
            return Err(Failure::invalid_harness(format!(
                "local store write leaf {} changed away from a regular file",
                path.display()
            )));
        }
        file.write_all(contents).map_err(Failure::from)?;
        debug_assert!(!path.as_path().as_os_str().is_empty());
        debug_assert!(file.metadata().is_ok_and(|meta| meta.is_file()));
        file.flush().map_err(Failure::from)
    }

    /// Replaces `path` through a synchronized stage in the same directory, so a crash leaves its
    /// previous or its new content. A failure after the leaf changed is an uncertain external
    /// outcome.
    pub fn publish(&self, path: &Locator, contents: &[u8]) -> Result<()> {
        crate::node_state::publication::publish_regular_file(
            &self.dir,
            path.as_path(),
            contents,
            None,
            crate::node_state::publication::Replacement::Replace,
        )
    }

    /// Creates `path` through a synchronized stage without replacement: an existing member is never
    /// overwritten, and a crash leaves the path absent or whole.
    pub fn publish_new(&self, path: &Locator, contents: &[u8]) -> Result<()> {
        crate::node_state::publication::publish_regular_file(
            &self.dir,
            path.as_path(),
            contents,
            None,
            crate::node_state::publication::Replacement::NoReplace,
        )
    }

    pub fn remove_file(&self, path: &Locator) -> Result<()> {
        self.dir.remove_file(path.as_path()).map_err(Failure::from)
    }

    pub fn remove_dir_all(&self, path: &Locator) -> Result<()> {
        self.dir.remove_dir_all(path.as_path()).map_err(Failure::from)
    }

    pub fn try_exists(&self, path: &Locator) -> Result<bool> {
        self.entry_kind_optional(path).map(|kind| kind.is_some())
    }

    pub fn entry_kind(&self, path: &Locator) -> Result<MemberKind> {
        self.entry_kind_optional(path)?
            .ok_or_else(|| Failure::invalid_harness(format!("local store path {} does not exist", path.display())))
    }

    pub fn entry_kind_optional(&self, path: &Locator) -> Result<Option<MemberKind>> {
        match self.dir.symlink_metadata(path.as_path()) {
            Ok(metadata) => Ok(Some(super::paths::entry_kind(&metadata.file_type()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Failure::from(error)),
        }
    }

    pub fn list_entries(&self, path: &Locator) -> Result<Vec<Member>> {
        let mut entries = Vec::new();
        for entry_result in self.dir.read_dir(path.as_path()).map_err(Failure::from)? {
            let entry = entry_result.map_err(Failure::from)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            // A publication stage is never a member; the next publication of its leaf removes it.
            if crate::node_state::publication::is_stage(&name) {
                continue;
            }
            let entry_path = path.join(&name)?;
            let kind = super::paths::entry_kind(&entry.file_type().map_err(Failure::from)?);
            if entries.len() >= super::paths::MAX_LOCAL_STORE_ENTRIES {
                return Err(super::paths::entry_limit_error());
            }
            entries.push(Member {
                name,
                path: entry_path,
                kind,
            });
        }
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        debug_assert!(entries.len() <= super::paths::MAX_LOCAL_STORE_ENTRIES);
        debug_assert!(entries.windows(2).all(|pair| pair[0].name <= pair[1].name));
        Ok(entries)
    }

    pub fn list_file_names(&self, path: &Locator) -> Result<Vec<String>> {
        let entries = self.list_entries(path)?;
        let mut names = Vec::new();
        for entry in entries {
            if entry.kind == MemberKind::File {
                if names.len() >= super::paths::MAX_LOCAL_STORE_ENTRIES {
                    return Err(super::paths::entry_limit_error());
                }
                names.push(entry.name);
            }
        }
        Ok(names)
    }

    /// Create one new database member in an existing parent, without replacing prior bytes.
    pub fn create_database_file(&self, path: &Locator) -> Result<std::fs::File> {
        let mut options = cap_std::fs::OpenOptions::new();
        options.read(true).write(true).create_new(true).follow(cap_fs_ext::FollowSymlinks::No);
        let file = self.dir.open_with(path.as_path(), &options).map_err(Failure::from)?;
        Ok(file.into_std())
    }

    pub fn open_database_file(&self, path: &Locator) -> Result<std::fs::File> {
        match self.dir.symlink_metadata(path.as_path()) {
            Ok(metadata) => {
                let kind = super::paths::entry_kind(&metadata.file_type());
                if kind != MemberKind::File {
                    return Err(Failure::invalid_harness(format!(
                        "database leaf {} must be a regular file, got {kind:?}",
                        path.display()
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(Failure::from(error)),
        }

        if let Some(parent) = path.as_path().parent()
            && !parent.as_os_str().is_empty()
        {
            let parent_path = Locator {
                relative: parent.to_path_buf(),
            };
            self.create_dir_all(&parent_path)?;
        }

        let mut options = cap_std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).follow(cap_fs_ext::FollowSymlinks::No);
        let file = self.dir.open_with(path.as_path(), &options).map_err(Failure::from)?;
        if !file.metadata().map_err(Failure::from)?.is_file() {
            return Err(Failure::invalid_harness(format!(
                "database leaf {} must remain a regular file after open",
                path.display()
            )));
        }
        debug_assert!(!path.as_path().as_os_str().is_empty());
        debug_assert!(file.metadata().is_ok_and(|meta| meta.is_file()));
        Ok(file.into_std())
    }
}

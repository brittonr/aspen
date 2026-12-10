type Locator = super::paths::Locator;
type MemberKind = super::paths::MemberKind;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;
type StorageRoot = super::ops::StorageRoot;

/// How [`StorageRoot::publish_content_member`] settled one immutable content-addressed member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentMember {
    /// The member was absent and is now published whole.
    Created,
    /// The member existed and the caller's verification accepted its bytes; it was left untouched.
    Existing,
    /// The member held a proper prefix (possibly empty) of the expected bytes, the trace of a torn
    /// non-durable write, and was replaced whole. `torn_len` is the length found.
    RepairedTorn { torn_len: u64 },
}

impl StorageRoot {
    /// Stores one immutable content-addressed member.
    ///
    /// An absent member is created through a synchronized stage without replacement, so a crash
    /// leaves it absent or whole. An existing member, including one another writer publishes
    /// concurrently, is checked: bytes that are a proper prefix of `contents` (a torn write) are
    /// replaced through a synchronized stage and reported as [`ContentMember::RepairedTorn`]; any
    /// other bytes must pass `verify`, whose error is returned unchanged. Content directories are
    /// flat and unbounded, so these publications never read the directory to sweep stale stages;
    /// store scans skip stage names.
    // r[impl molten.artifacts.local_evidence_ledger.torn_member_repair]
    // r[impl molten.chunk_store.torn_member_repair]
    pub fn publish_content_member(
        &self,
        path: &Locator,
        contents: &[u8],
        verify: impl FnOnce(&[u8]) -> Result<()>,
    ) -> Result<ContentMember> {
        if self.try_exists(path)? || !self.published_new(path, contents)? {
            return self.settle_existing_member(path, contents, verify);
        }
        Ok(ContentMember::Created)
    }

    /// Publishes an absent member; `false` when a no-replace refusal met a member another writer
    /// created meanwhile. An uncertain outcome and every other failure propagate.
    pub(super) fn published_new(&self, path: &Locator, contents: &[u8]) -> Result<bool> {
        let Err(error) = self.publish_member(path, contents, crate::node_state::publication::Replacement::NoReplace)
        else {
            return Ok(true);
        };
        let is_uncertain = error.class() == Some(crate::error::FailureClass::UncertainExternalOutcome);
        if !is_uncertain && self.entry_kind_optional(path)? == Some(MemberKind::File) {
            return Ok(false);
        }
        Err(error)
    }

    fn settle_existing_member(
        &self,
        path: &Locator,
        contents: &[u8],
        verify: impl FnOnce(&[u8]) -> Result<()>,
    ) -> Result<ContentMember> {
        let existing = self.read(path)?;
        if is_torn_prefix(&existing, contents) {
            self.publish_member(path, contents, crate::node_state::publication::Replacement::Replace)?;
            return Ok(ContentMember::RepairedTorn {
                torn_len: existing.len() as u64,
            });
        }
        verify(&existing)?;
        Ok(ContentMember::Existing)
    }

    fn publish_member(
        &self,
        path: &Locator,
        contents: &[u8],
        replacement: crate::node_state::publication::Replacement,
    ) -> Result<()> {
        crate::node_state::publication::publish_staged_file(
            &self.dir,
            path.as_path(),
            contents,
            crate::node_state::publication::PublishOptions {
                unix_mode: None,
                replacement,
                stale_stages: crate::node_state::publication::StaleStages::Keep,
            },
        )
    }

    /// The length of the regular file at `path`; `None` when the path is absent or not a regular
    /// file. Never follows a symbolic link.
    pub fn regular_file_len(&self, path: &Locator) -> Result<Option<u64>> {
        match self.dir.symlink_metadata(path.as_path()) {
            Ok(metadata) if super::paths::entry_kind(&metadata.file_type()) == MemberKind::File => {
                Ok(Some(metadata.len()))
            }
            Ok(_) => Ok(None),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(MoltenError::from(error)),
        }
    }
}

/// Whether `existing` is a proper prefix of `expected`: what a crash leaves of a
/// create-truncate-write whose data had not reached the disk.
fn is_torn_prefix(existing: &[u8], expected: &[u8]) -> bool {
    existing.len() < expected.len() && expected.starts_with(existing)
}

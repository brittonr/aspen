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
    fn published_new(&self, path: &Locator, contents: &[u8]) -> Result<bool> {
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
            Ok(metadata) if entry_kind(&metadata.file_type()) == MemberKind::File => Ok(Some(metadata.len())),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(MoltenError::from(error)),
        }
    }
}

/// Whether `existing` is a proper prefix of `expected`: what a crash leaves of a create-truncate-write
/// whose data had not reached the disk.
fn is_torn_prefix(existing: &[u8], expected: &[u8]) -> bool {
    existing.len() < expected.len() && expected.starts_with(existing)
}

#[cfg(test)]
mod repair_tests {
    use super::*;

    const EXPECTED: &[u8] = b"canonical member bytes";

    fn temp_root() -> (cap_tempfile::TempDir, StorageRoot) {
        let temp = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("temporary directory");
        let dir = temp.open_dir(".").expect("root capability");
        (temp, StorageRoot::from_dir(Kind::Ledger, dir))
    }

    fn locator(path: &str) -> Locator {
        Locator::parse(path).expect("locator")
    }

    fn deny_foreign(existing: &[u8]) -> Result<()> {
        if existing == EXPECTED {
            return Ok(());
        }
        Err(MoltenError::invalid_harness("foreign member bytes"))
    }

    fn entry_names(root: &StorageRoot) -> Vec<String> {
        let mut names = root
            .dir
            .open_dir("content")
            .expect("content directory")
            .entries()
            .expect("entries")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    // r[verify molten.chunk_store.torn_member_repair]
    #[test]
    fn absent_members_are_published_and_torn_prefixes_replaced() {
        let (_temp, root) = temp_root();
        let path = locator("content/member.bin");
        let created = root.publish_content_member(&path, EXPECTED, deny_foreign).expect("create");
        assert_eq!(created, ContentMember::Created);
        let intact = root.publish_content_member(&path, EXPECTED, deny_foreign).expect("intact");
        assert_eq!(intact, ContentMember::Existing);
        for torn_len in [0, 1, EXPECTED.len() - 1] {
            root.write(&path, &EXPECTED[..torn_len]).expect("tear member");
            let settled = root.publish_content_member(&path, EXPECTED, deny_foreign).expect("repair");
            assert_eq!(settled, ContentMember::RepairedTorn {
                torn_len: torn_len as u64
            });
            assert_eq!(root.read(&path).expect("member"), EXPECTED);
        }
        assert_eq!(entry_names(&root), vec!["member.bin".to_string()], "no stage or lock remains");
    }

    // r[verify molten.chunk_store.torn_member_repair]
    #[test]
    fn other_existing_bytes_return_the_verification_error_unchanged() {
        let (_temp, root) = temp_root();
        let path = locator("content/member.bin");
        let mut longer = EXPECTED.to_vec();
        longer.push(b'!');
        for foreign in [b"canonical member bytez".to_vec(), vec![0; EXPECTED.len()], longer, b"other".to_vec()] {
            root.write(&path, &foreign).expect("seed member");
            let error = root.publish_content_member(&path, EXPECTED, deny_foreign).expect_err("foreign bytes denied");
            assert!(error.to_string().contains("foreign member bytes"), "{error}");
            assert_eq!(root.read(&path).expect("member"), foreign, "a denied member is left as found");
        }
    }

    /// Publishes `path` while another writer creates it with `concurrent` at the moment the
    /// publication reaches its leaf lock, so the no-replace link meets an existing member.
    fn publish_against_concurrent_writer(root: &StorageRoot, path: &Locator, concurrent: &[u8]) -> ContentMember {
        let writer = root.dir.try_clone().expect("concurrent writer capability");
        let leaf = path.as_path().to_path_buf();
        let mut pending = Some(concurrent.to_vec());
        crate::node_state::publication_seam::set_before_lock(move |_lock| {
            if let Some(bytes) = pending.take() {
                writer.write(&leaf, bytes).expect("concurrent writer");
            }
        });
        let settled = root.publish_content_member(path, EXPECTED, deny_foreign);
        crate::node_state::publication_seam::clear_before_lock();
        settled.expect("settled publication")
    }

    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    // r[verify molten.chunk_store.torn_member_repair]
    #[test]
    fn a_member_created_meanwhile_is_verified_or_repaired() {
        let (_temp, root) = temp_root();
        let whole = locator("content/whole.bin");
        assert_eq!(publish_against_concurrent_writer(&root, &whole, EXPECTED), ContentMember::Existing);
        assert_eq!(root.read(&whole).expect("whole member"), EXPECTED);
        let torn = locator("content/torn.bin");
        let settled = publish_against_concurrent_writer(&root, &torn, &EXPECTED[..4]);
        assert_eq!(settled, ContentMember::RepairedTorn { torn_len: 4 });
        assert_eq!(root.read(&torn).expect("repaired member"), EXPECTED);
        let directory = locator("content/directory.bin");
        root.create_dir_all(&directory).expect("directory leaf");
        assert!(root.published_new(&directory, EXPECTED).is_err(), "a non-file leaf is not a member");
    }

    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    // r[verify molten.chunk_store.torn_member_repair]
    #[test]
    fn content_member_publication_never_sweeps_the_directory() {
        let (_temp, root) = temp_root();
        let path = locator("content/member.bin");
        root.publish_content_member(&path, EXPECTED, deny_foreign).expect("create");
        let content = root.dir.open_dir("content").expect("content directory");
        let stale = format!(".stage.{}.member.bin.stage-1-0", "member.bin".len());
        content.write(&stale, b"interrupted publication").expect("stale stage");
        root.write(&path, b"").expect("tear member");
        let settled = root.publish_content_member(&path, EXPECTED, deny_foreign).expect("repair");
        assert_eq!(settled, ContentMember::RepairedTorn { torn_len: 0 });
        root.publish_content_member(&locator("content/other.bin"), EXPECTED, deny_foreign).expect("other member");
        assert!(content.exists(&stale), "a content-member publication read the directory to sweep");
        root.publish(&path, EXPECTED).expect("sweeping publication");
        assert!(!content.exists(&stale), "the control publication sweeps the well-formed stale stage");
    }
}

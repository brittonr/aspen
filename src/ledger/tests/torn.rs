use super::*;

#[test]
fn bounded_read_enforces_exact_bytes_and_rechecks_content_identity() {
    let workspace = crate::test_support::process_workspace("ledger-bounded-read").expect("owned workspace");
    let root = open_capability_ledger_root(workspace.as_ref()).expect("open ledger");
    let artifact = crate::codec::record("bounded-read-control", vec![crate::codec::string("original")]);
    let bytes = crate::codec::canonical_bytes(&artifact).expect("canonical bytes");
    let imported = import_artifact_with_root(&root, &artifact).expect("import artifact");
    let maximum = u64::try_from(bytes.len()).expect("fixture size");
    assert_eq!(
        read_artifact_bounded_with_root(&root, &imported.artifact_ref, maximum).expect("exact limit"),
        artifact
    );
    assert!(read_artifact_bounded_with_root(&root, &imported.artifact_ref, maximum - 1).is_err());
    let changed = crate::codec::canonical_bytes(&crate::codec::string("changed")).expect("changed bytes");
    root.root()
        .write(&content_store_path(&imported.artifact_ref).expect("content locator"), &changed)
        .expect("adversarial rewrite");
    assert!(read_artifact_bounded_with_root(&root, &imported.artifact_ref, maximum).is_err());
}

#[test]
fn bounded_read_denies_deep_packed_values_before_tree_allocation() {
    let workspace = crate::test_support::process_workspace("ledger-bounded-depth").expect("owned workspace");
    let root = open_capability_ledger_root(workspace.as_ref()).expect("open ledger");
    let depth = crate::codec::packed_bounds::MAX_DEPTH + 1;
    let mut bytes = vec![u8::from(preserves::packed::constants::Tag::Sequence); depth];
    bytes.push(u8::from(preserves::packed::constants::Tag::True));
    bytes.extend(std::iter::repeat_n(u8::from(preserves::packed::constants::Tag::End), depth));
    let reference = crate::codec::content_ref_from_bytes(&bytes);
    root.root()
        .write(&content_store_path(&reference).expect("content locator"), &bytes)
        .expect("adversarial packed value");
    assert!(
        read_artifact_bounded_with_root(&root, &reference, u64::try_from(bytes.len()).expect("fixture size")).is_err()
    );
}

#[cfg(unix)]
#[test]
fn bounded_read_denies_symlink_and_fifo_members_without_waiting_for_a_writer() {
    let workspace = crate::test_support::process_workspace("ledger-bounded-kind").expect("owned workspace");
    let root = open_capability_ledger_root(workspace.as_ref()).expect("open ledger");
    let artifact = crate::codec::string("file-kind-control");
    let imported = import_artifact_with_root(&root, &artifact).expect("import artifact");
    let path = content_store_path(&imported.artifact_ref).expect("content locator");
    let directory = root.root().try_clone_dir().expect("retained capability");
    directory.rename(path.as_path(), &directory, "original").expect("retain original");
    directory.symlink("../original", path.as_path()).expect("hostile symlink");
    assert!(read_artifact_bounded_with_root(&root, &imported.artifact_ref, 1_024).is_err());
    directory.remove_file(path.as_path()).expect("remove owned symlink");
    rustix::fs::mkfifoat(&directory, path.as_path(), rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR)
        .expect("owned FIFO");
    assert!(read_artifact_bounded_with_root(&root, &imported.artifact_ref, 1_024).is_err());
}

#[test]
fn versioned_crypto_status_keeps_its_kind_and_audit_retention_class() {
    // r[verify molten.crypto_identity.status_handle_reference]
    for label in ["fabric-crypto-status-v1", "fabric-crypto-status-v2"] {
        let status = crate::codec::record(label, vec![crate::codec::string("status")]);
        assert_eq!(artifact_kind(&status), "fabric-crypto-status");
        assert_eq!(retention_class(artifact_kind(&status)), crate::custody::CLASS_AUDIT_RECEIPT);
    }
}

struct TornFixture {
    workspace: crate::test_support::ProcessWorkspace,
    root: CapabilityLedgerRoot,
    artifact: preserves::IOValue,
    artifact_ref: String,
    bytes: Vec<u8>,
}

impl TornFixture {
    fn new(label: &str) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("owned workspace");
        let root = open_capability_ledger_root(workspace.as_ref()).expect("open ledger");
        ensure_dirs_with_root(&root).expect("ledger dirs");
        let artifact = crate::codec::record("torn-member-control", vec![
            crate::codec::string("heartbeat"),
            crate::codec::u64_value(23),
        ]);
        let artifact_ref = crate::codec::canonical_hash(&artifact).expect("artifact ref");
        let bytes = crate::codec::canonical_bytes(&artifact).expect("canonical bytes");
        Self {
            workspace,
            root,
            artifact,
            artifact_ref,
            bytes,
        }
    }

    fn member_path(&self) -> std::path::PathBuf {
        self.workspace.join("content").join(filename_for_ref(&self.artifact_ref).expect("filename"))
    }

    fn seed(&self, bytes: &[u8]) {
        let path = content_store_path(&self.artifact_ref).expect("content locator");
        self.root.root().write(&path, bytes).expect("seed member");
    }

    fn member(&self) -> Vec<u8> {
        std::fs::read(self.member_path()).expect("member bytes")
    }

    fn content_names(&self) -> Vec<String> {
        let mut names = std::fs::read_dir(self.workspace.join("content"))
            .expect("content dir")
            .map(|entry| entry.expect("content entry").file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    fn assert_repaired(&self, imported: &Import, torn_len: usize) {
        let expected_len = self.bytes.len() as u64;
        assert_eq!(
            imported.torn_repair,
            Some(TornMemberRepair {
                torn_len: torn_len as u64,
                expected_len
            })
        );
        assert_eq!(self.member(), self.bytes, "the member holds the canonical bytes");
        assert_eq!(read_artifact_with_root(&self.root, &self.artifact_ref).expect("readback"), self.artifact);
        let expected_receipt = import_receipt_value(&ImportReceiptInput {
            artifact_ref: &self.artifact_ref,
            artifact_kind: "artifact",
            torn_repair: imported.torn_repair.as_ref(),
        });
        assert_eq!(imported.receipt_value, expected_receipt);
        let text = crate::codec::to_text(&imported.receipt_value).expect("receipt text");
        assert!(text.contains("<check \"torn-member-repair\" \"pass\">"), "{text}");
        assert!(text.contains(&format!("<torn-length {torn_len}>")), "{text}");
        assert_eq!(self.content_names(), vec![filename_for_ref(&self.artifact_ref).expect("filename")]);
    }
}

#[test]
fn import_repairs_an_empty_torn_member() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let fixture = TornFixture::new("ledger-torn-empty");
    fixture.seed(&[]);
    let imported = import_artifact_with_root(&fixture.root, &fixture.artifact).expect("repairing import");
    fixture.assert_repaired(&imported, 0);
}

#[test]
fn import_repairs_a_truncated_prefix_member() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let fixture = TornFixture::new("ledger-torn-prefix");
    let torn_len = fixture.bytes.len() - 1;
    fixture.seed(&fixture.bytes[..torn_len]);
    let imported = import_artifact_with_root(&fixture.root, &fixture.artifact).expect("repairing import");
    fixture.assert_repaired(&imported, torn_len);
}

#[test]
fn import_denies_members_that_are_not_a_torn_prefix() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let fixture = TornFixture::new("ledger-torn-deny");
    let other = crate::codec::canonical_bytes(&crate::codec::string("other")).expect("other");
    fixture.seed(&other);
    let error = import_artifact_with_root(&fixture.root, &fixture.artifact).expect_err("different ref");
    assert!(error.to_string().contains("contains corrupted bytes hashing to"), "{error}");
    assert_eq!(fixture.member(), other, "a denied member is left as found");
    let mut flipped = fixture.bytes.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 0x01;
    let zero_filled = vec![0; fixture.bytes.len()];
    let mut extended = fixture.bytes.clone();
    extended.push(0x84);
    for seeded in [flipped, zero_filled, extended] {
        fixture.seed(&seeded);
        assert!(import_artifact_with_root(&fixture.root, &fixture.artifact).is_err(), "{seeded:?} was accepted");
        assert_eq!(fixture.member(), seeded, "a denied member is left as found");
    }
}

#[cfg(unix)]
#[test]
fn import_leaves_an_intact_member_untouched() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    use std::os::unix::fs::MetadataExt;

    let fixture = TornFixture::new("ledger-torn-intact");
    let first = import_artifact_with_root(&fixture.root, &fixture.artifact).expect("first import");
    let inode = std::fs::metadata(fixture.member_path()).expect("member metadata").ino();
    let second = import_artifact_with_root(&fixture.root, &fixture.artifact).expect("second import");
    for imported in [&first, &second] {
        assert_eq!(imported.torn_repair, None);
        assert_eq!(
            imported.receipt_value,
            import_receipt_value(&ImportReceiptInput {
                artifact_ref: &fixture.artifact_ref,
                artifact_kind: "artifact",
                torn_repair: None,
            })
        );
    }
    let text = crate::codec::to_text(&second.receipt_value).expect("receipt text");
    assert!(!text.contains("torn-member-repair"), "{text}");
    assert_eq!(std::fs::metadata(fixture.member_path()).expect("member metadata").ino(), inode);
    assert_eq!(fixture.member(), fixture.bytes);
    assert_eq!(fixture.content_names(), vec![filename_for_ref(&fixture.artifact_ref).expect("filename")]);
}

#[test]
fn reads_do_not_repair_a_torn_member() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let fixture = TornFixture::new("ledger-torn-read");
    fixture.seed(&[]);
    let error = read_artifact_with_root(&fixture.root, &fixture.artifact_ref).expect_err("torn read");
    assert!(error.to_string().contains("packed input ends inside a value"), "{error}");
    let bound = fixture.bytes.len() as u64;
    assert!(read_artifact_bounded_with_root(&fixture.root, &fixture.artifact_ref, bound).is_err());
    assert!(fixture.member().is_empty(), "a read leaves the torn member as found");
}

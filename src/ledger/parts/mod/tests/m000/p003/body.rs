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
            let artifact = crate::preserves_rail::record("torn-member-control", vec![
                crate::preserves_rail::string("heartbeat"),
                crate::preserves_rail::u64_value(23),
            ]);
            let artifact_ref = crate::preserves_rail::canonical_hash(&artifact).expect("artifact ref");
            let bytes = crate::preserves_rail::canonical_bytes(&artifact).expect("canonical bytes");
            Self { workspace, root, artifact, artifact_ref, bytes }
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
            assert_eq!(imported.torn_repair, Some(TornMemberRepair { torn_len: torn_len as u64, expected_len }));
            assert_eq!(self.member(), self.bytes, "the member holds the canonical bytes");
            assert_eq!(read_artifact_with_root(&self.root, &self.artifact_ref).expect("readback"), self.artifact);
            let expected_receipt = import_receipt_value(&self.artifact_ref, "artifact", imported.torn_repair.as_ref());
            assert_eq!(imported.receipt_value, expected_receipt);
            let text = crate::preserves_rail::to_text(&imported.receipt_value).expect("receipt text");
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
        let other = crate::preserves_rail::canonical_bytes(&crate::preserves_rail::string("other")).expect("other");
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
            assert_eq!(imported.receipt_value, import_receipt_value(&fixture.artifact_ref, "artifact", None));
        }
        let text = crate::preserves_rail::to_text(&second.receipt_value).expect("receipt text");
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

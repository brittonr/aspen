#[test]
fn executable_measurement_retains_inode_across_name_replacement_and_rejects_symlink() {
    let workspace = crate::test_support::ProcessWorkspace::new("native-retained-executable").expect("owned workspace");
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace).expect("owned root");
    let path = crate::node_state::RelativePath::parse("callback").expect("artifact locator");
    root.write(&path, b"measured-before-replacement").expect("materialize owned artifact");
    let permissions = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700);
    std::fs::set_permissions(workspace.join("callback"), permissions).expect("owned executable mode");
    let executable = root.open_executable(&path).expect("retain regular executable capability");
    std::fs::rename(workspace.join("callback"), workspace.join("retained")).expect("replace artifact name");
    root.write(&path, b"different-replacement").expect("publish replacement name");
    assert_eq!(executable.read_bounded(128).expect("measure retained inode"), b"measured-before-replacement");
    assert_eq!(
        std::fs::read(executable.process_path().expect("retained process path")).expect("read retained process inode"),
        b"measured-before-replacement"
    );
    assert_eq!(root.read(&path, 128).expect("read replacement"), b"different-replacement");
    std::os::unix::fs::symlink("retained", workspace.join("linked")).expect("owned adversarial symlink");
    assert!(
        root.open_executable(&crate::node_state::RelativePath::parse("linked").expect("symlink locator"))
            .is_err()
    );
}

#[test]
fn optional_namespace_acquisition_does_not_create_missing_capabilities() {
    let workspace = crate::test_support::ProcessWorkspace::new("native-optional-namespace").expect("owned workspace");
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace).expect("owned root");
    let reg_path = crate::node_state::RelativePath::parse("registry").expect("namespace locator");
    let opt_path = crate::node_state::RelativePath::parse("optional").expect("child locator");
    let child_path = crate::node_state::RelativePath::parse("ledger/optional").expect("child root locator");
    assert!(root.existing_namespace(crate::node_state::NamespaceKind::Registry).expect("observe").is_none());
    assert!(!root.try_exists(&reg_path).expect("observe unchanged root"));
    let ledger = root.ledger().expect("explicitly prepare authorized ledger");
    assert!(ledger.existing_subdir(&opt_path).expect("observe optional child").is_none());
    assert!(!root.try_exists(&child_path).expect("observe unchanged ledger"));
}

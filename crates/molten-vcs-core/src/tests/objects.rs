use alloc::string::ToString;

#[test]
fn digest_validation_rejects_uppercase_short_and_non_hex() {
    let valid = super::digest("hello");
    assert_eq!(crate::model::VcsDigest::parse(valid.as_str()), Ok(valid.clone()));
    assert!(crate::model::VcsDigest::parse(&valid.as_str().to_uppercase()).is_err());
    assert!(crate::model::VcsDigest::parse("abcd").is_err());
    let mut bad = valid.as_str().to_string();
    bad.pop();
    bad.push('g');
    assert!(crate::model::VcsDigest::parse(&bad).is_err());

    // Deserialization must fail closed on invalid digest strings.
    let bad_json = "\"NOT_A_VALID_DIGEST\"";
    assert!(serde_json::from_str::<crate::model::VcsDigest>(bad_json).is_err());
}

#[test]
fn path_validation_rejects_traversal_and_malformed_paths() {
    assert!(crate::model::validate_relative_path("src/lib.rs").is_ok());
    assert!(crate::model::validate_relative_path("a/b/c.txt").is_ok());
    assert!(crate::model::validate_relative_path(".gitignore").is_ok());

    for bad in [
        "",
        ".",
        "..",
        "./src/lib.rs",
        "src/../lib.rs",
        "src/./lib.rs",
        "/etc/passwd",
        "src/",
        "src//lib.rs",
        "src\\lib.rs",
        "src/\0lib.rs",
        "src/\nlib.rs",
    ] {
        assert!(crate::model::validate_relative_path(bad).is_err(), "expected invalid path to be rejected: {bad:?}");
    }
}

#[test]
fn tree_digest_is_order_independent_and_rejects_duplicates() {
    let b1 = crate::model::VcsBlob::from_bytes(b"alpha".to_vec());
    let b2 = crate::model::VcsBlob::from_bytes(b"beta".to_vec());
    b1.verify().expect("blob 1 verify");
    b2.verify().expect("blob 2 verify");

    let e1 = crate::model::VcsTreeEntry::new(
        "a/first.txt".to_string(),
        b1.digest.clone(),
        crate::model::VcsFileMode::Regular,
        5,
    )
    .expect("entry 1");
    let e2 = crate::model::VcsTreeEntry::new(
        "b/second.sh".to_string(),
        b2.digest.clone(),
        crate::model::VcsFileMode::Executable,
        4,
    )
    .expect("entry 2");

    let d_forward = crate::model::compute_tree_digest(&[e1.clone(), e2.clone()]).expect("forward digest");
    let d_reverse = crate::model::compute_tree_digest(&[e2.clone(), e1.clone()]).expect("reverse digest");
    assert_eq!(d_forward, d_reverse);

    let dup_err = crate::model::compute_tree_digest(&[e1.clone(), e1]).expect_err("duplicate path rejected");
    assert!(matches!(dup_err, crate::model::VcsModelError::DuplicateTreePath { .. }));
}

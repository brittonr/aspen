use crate::blocks::blob_store::PersistentBlobStore;
use crate::blocks::blob_store::iroh_hash_from_ref;
use crate::blocks::blob_store::ref_from_iroh_hash;

#[test]
fn persistent_blob_store_round_trips_deduplicates_and_survives_reopen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let payload = b"persistent-capability-rooted-iroh-blob-payload".to_vec();
    let expected_ref = crate::codec::content_ref_from_bytes(&payload);

    {
        let store = PersistentBlobStore::open(dir.path()).expect("open store");
        let first = store.put_verified(Some(&expected_ref), &payload).expect("put verified");
        assert_eq!(first.blob_ref, expected_ref);
        assert_eq!(first.byte_len, payload.len() as u64);
        assert!(!first.deduplicated);
        assert_eq!(ref_from_iroh_hash(first.iroh_hash), expected_ref);
        assert_eq!(iroh_hash_from_ref(&expected_ref).expect("iroh hash"), first.iroh_hash);

        let dup = store.put_verified(Some(&expected_ref), &payload).expect("dedup put");
        assert!(dup.deduplicated, "identical verified blob must deduplicate");
    }

    // Reopen from disk and verify readback + listing.
    let reopened = PersistentBlobStore::open(dir.path()).expect("reopen store");
    assert!(reopened.contains_verified(&expected_ref).expect("contains verified"));
    let read_back = reopened.get_verified(&expected_ref, Some(payload.len() as u64)).expect("get verified");
    assert_eq!(read_back, payload);
    assert_eq!(reopened.list_blob_refs().expect("list"), vec![expected_ref]);
}

#[test]
fn persistent_blob_store_rejects_corruption_truncation_oversize_traversal_and_symlinks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = PersistentBlobStore::open_with_max_bytes(dir.path(), 64).expect("open bounded store");

    // 1. Reject empty & oversized payloads on write.
    assert!(store.put_verified(None, b"").is_err(), "empty blob must fail closed");
    assert!(store.put_verified(None, &[0xAA; 65]).is_err(), "oversized blob must fail closed");

    // 2. Reject digest mismatch on write.
    let good = b"good-blob-bytes";
    let wrong_ref = crate::codec::content_ref_from_bytes(b"other-blob-bytes");
    assert!(store.put_verified(Some(&wrong_ref), good).is_err(), "BLAKE3 mismatch on write must fail closed");

    // 3. Reject path traversal & malformed refs on read/write.
    for bad_ref in [
        "../etc/passwd",
        "blake3:../escape",
        "blake3:00/11",
        "blake3:NOTHEX",
        "blake3:deadbeef",
        "sha256:0000000000000000000000000000000000000000000000000000000000000000",
    ] {
        assert!(store.get_verified(bad_ref, None).is_err(), "bad ref must fail closed: {bad_ref}");
        assert!(store.put_verified(Some(bad_ref), good).is_err(), "bad ref write must fail closed: {bad_ref}");
    }

    // 4. Reject corrupted & truncated reads on disk.
    let put = store.put_verified(None, good).expect("put good");
    let hex_part = put.blob_ref.strip_prefix("blake3:").expect("hex");
    let disk_file = dir.path().join("blobs").join(format!("blake3_{hex_part}.bin"));

    // Truncate on disk.
    std::fs::write(&disk_file, &good[..4]).expect("truncate on disk");
    assert!(
        store.get_verified(&put.blob_ref, Some(good.len() as u64)).is_err(),
        "truncated read must fail closed"
    );
    assert!(store.get_verified(&put.blob_ref, None).is_err(), "truncated digest must fail closed");

    // Corrupt same-length bytes on disk: both get_verified AND put_verified must fail closed!
    let mut flipped = good.to_vec();
    flipped[0] ^= 0xFF;
    std::fs::write(&disk_file, &flipped).expect("corrupt on disk");
    assert!(
        store.get_verified(&put.blob_ref, Some(good.len() as u64)).is_err(),
        "bit-flipped blob must fail closed on read"
    );
    assert!(
        store.put_verified(Some(&put.blob_ref), good).is_err(),
        "bit-flipped on-disk blob must fail closed on put_verified"
    );
    assert!(store.contains_verified(&put.blob_ref).is_err(), "contains_verified must fail closed on corruption");

    // Oversized file planted on disk (> max_blob_bytes=64): BOTH get_verified and put_verified
    // must fail closed before reading/allocating the oversized file into RAM!
    std::fs::write(&disk_file, vec![0xEE; 128]).expect("write oversized file on disk");
    assert!(
        store.get_verified(&put.blob_ref, None).is_err(),
        "oversized on-disk blob must fail closed on get_verified"
    );
    assert!(
        store.put_verified(Some(&put.blob_ref), good).is_err(),
        "oversized on-disk blob must fail closed on put_verified without loading into RAM"
    );
    assert!(
        store.contains_verified(&put.blob_ref).is_err(),
        "oversized on-disk blob must fail closed on contains_verified"
    );

    // 5. Reject symlink escape on Unix.
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("outside dir");
        let secret_file = outside.path().join("secret.txt");
        std::fs::write(&secret_file, b"outside-secret").expect("write secret");
        let sym_ref = crate::codec::content_ref_from_bytes(b"outside-secret");
        let sym_hex = sym_ref.strip_prefix("blake3:").expect("hex");
        let sym_path = dir.path().join("blobs").join(format!("blake3_{sym_hex}.bin"));
        std::os::unix::fs::symlink(&secret_file, &sym_path).expect("create symlink");
        assert!(store.get_verified(&sym_ref, None).is_err(), "symlink escape on read must fail closed");
        assert!(store.contains_verified(&sym_ref).is_err(), "symlink escape on contains must fail closed");
        assert!(
            store.put_verified(Some(&sym_ref), b"outside-secret").is_err(),
            "symlink escape on write must fail closed"
        );
        assert!(store.list_blob_refs().is_err(), "list_blob_refs must fail closed on symlink entry");
    }
}

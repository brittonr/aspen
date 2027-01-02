//! Torn immutable members: a crash left a proper prefix of a member's bytes.

const OBJECT: &[u8] = b"aaaabbbbcccc";

fn workspace(label: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(label).expect("create isolated chunk workspace")
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum MemberDir {
    Manifests,
    Chunks,
    Blobs,
}

impl MemberDir {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Manifests => "manifests",
            Self::Chunks => "chunks",
            Self::Blobs => "blobs",
        }
    }
}

fn member_file(root: &std::path::Path, dir: MemberDir, reference: &str) -> std::path::PathBuf {
    root.join(dir.as_str()).join(super::filename_for_ref(reference).expect("member file name"))
}

fn torn_repairs(root: &std::path::Path) -> Vec<crate::blocks::ChunkReceipt> {
    crate::blocks::list_receipt_refs(root)
        .expect("list receipts")
        .iter()
        .map(|receipt_ref| crate::blocks::read_receipt(root, receipt_ref).expect("read receipt"))
        .filter(|receipt| receipt.operation == "torn-member-repair")
        .collect()
}

fn repair_text(receipt: &crate::blocks::ChunkReceipt) -> String {
    crate::codec::to_text(&receipt.value).expect("receipt text")
}

/// The text of the one repair receipt that names `member_ref`.
fn repair_naming<'a>(repairs: &'a [String], member_ref: &str) -> &'a str {
    let mut naming = repairs.iter().filter(|text| text.contains(member_ref));
    let text = naming.next().unwrap_or_else(|| panic!("no repair names {member_ref}: {repairs:?}"));
    assert!(naming.next().is_none(), "one repair per member");
    text
}

fn assert_only_members(dir: &std::path::Path) {
    for entry in std::fs::read_dir(dir).expect("member dir") {
        let name = entry.expect("member entry").file_name().to_string_lossy().into_owned();
        assert!(name.starts_with("blake3_"), "unexpected entry {name}");
        assert!(name.ends_with(".bin"), "unexpected entry {name}");
    }
}

#[test]
fn put_repairs_torn_manifest_and_chunk_members() {
    // r[verify molten.chunk_store.torn_member_repair]
    let root = workspace("chunk-torn-put");
    let first = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("first put");
    let manifest_path = member_file(&root, MemberDir::Manifests, &first.manifest_ref);
    let chunk_path = member_file(&root, MemberDir::Chunks, &first.chunk_refs[1]);
    let manifest_bytes = std::fs::read(&manifest_path).expect("manifest bytes");
    std::fs::write(&manifest_path, b"").expect("tear manifest");
    std::fs::write(&chunk_path, b"bb").expect("tear chunk");

    let second = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("repairing put");
    assert_eq!(second.manifest_ref, first.manifest_ref);
    assert_eq!(second.dedup_hits, first.chunk_refs.len() - 1, "a repaired chunk is not a dedup hit");
    assert_eq!(std::fs::read(&manifest_path).expect("manifest"), manifest_bytes);
    assert_eq!(std::fs::read(&chunk_path).expect("chunk"), b"bbbb");
    assert_eq!(crate::blocks::read_object(&root, &first.manifest_ref).expect("read").bytes, OBJECT);
    let repairs = torn_repairs(&root).iter().map(repair_text).collect::<Vec<_>>();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    assert!(repair_naming(&repairs, &first.manifest_ref).contains("<torn-length 0>"));
    assert!(repair_naming(&repairs, &first.chunk_refs[1]).contains("<torn-length 2>"));
    assert_only_members(&root.join("chunks"));
    assert_only_members(&root.join("manifests"));
}

#[cfg(unix)]
fn inode(path: &std::path::Path) -> u64 {
    use std::os::unix::fs::MetadataExt;

    std::fs::metadata(path).expect("member metadata").ino()
}

#[cfg(unix)]
#[test]
fn put_leaves_intact_members_untouched_and_records_no_repair() {
    // r[verify molten.chunk_store.torn_member_repair]
    let root = workspace("chunk-torn-intact");
    let first = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("first put");
    let manifest_path = member_file(&root, MemberDir::Manifests, &first.manifest_ref);
    let chunk_path = member_file(&root, MemberDir::Chunks, &first.chunk_refs[0]);
    let inodes = (inode(&manifest_path), inode(&chunk_path));
    let second = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("second put");
    assert_eq!(second.dedup_hits, first.chunk_refs.len());
    assert_eq!((inode(&manifest_path), inode(&chunk_path)), inodes, "intact members are not rewritten");
    assert!(torn_repairs(&root).is_empty());
}

#[test]
fn put_denies_a_non_file_chunk_with_a_dedup_receipt() {
    // r[verify molten.chunk_store.torn_member_repair]
    let root = workspace("chunk-torn-kind");
    let first = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("first put");
    let chunk_path = member_file(&root, MemberDir::Chunks, &first.chunk_refs[1]);
    std::fs::remove_file(&chunk_path).expect("remove chunk");
    std::fs::create_dir(&chunk_path).expect("directory at chunk path");
    let error = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect_err("non-file chunk denied");
    assert!(error.to_string().contains("must be a regular file"), "{error}");
    let denials = crate::blocks::list_receipt_refs(&root)
        .expect("list receipts")
        .iter()
        .map(|receipt_ref| crate::blocks::read_receipt(&root, receipt_ref).expect("read receipt"))
        .filter(|receipt| receipt.operation == "dedup-hit" && receipt.decision == "deny")
        .collect::<Vec<_>>();
    assert_eq!(denials.len(), 1);
    assert_eq!(denials[0].chunk_refs, vec![first.chunk_refs[1].clone()]);
}

#[test]
fn sync_repairs_a_torn_destination_manifest_and_chunk() {
    // r[verify molten.chunk_store.torn_member_repair]
    let source = workspace("chunk-torn-sync-source");
    let dest = workspace("chunk-torn-sync-dest");
    let put = crate::blocks::put_bytes(&source, "artifact", OBJECT, 4).expect("put source");
    crate::blocks::sync_missing_chunks(&source, &dest, &put.manifest_ref).expect("first sync");
    let manifest_path = member_file(&dest, MemberDir::Manifests, &put.manifest_ref);
    let manifest_bytes = std::fs::read(&manifest_path).expect("manifest bytes");
    std::fs::write(&manifest_path, b"").expect("tear manifest");
    let resync = crate::blocks::sync_missing_chunks(&source, &dest, &put.manifest_ref).expect("manifest repair");
    assert!(resync.missing_before.is_empty());
    assert_eq!(std::fs::read(&manifest_path).expect("manifest"), manifest_bytes);
    let repairs = torn_repairs(&dest).iter().map(repair_text).collect::<Vec<_>>();
    assert_eq!(repairs.len(), 1, "{repairs:?}");
    assert!(repair_naming(&repairs, &put.manifest_ref).contains("<torn-length 0>"));

    let chunk_path = member_file(&dest, MemberDir::Chunks, &put.chunk_refs[1]);
    std::fs::write(&chunk_path, b"bb").expect("tear chunk");
    let resync = crate::blocks::sync_missing_chunks(&source, &dest, &put.manifest_ref).expect("chunk repair");
    assert_eq!(resync.fetched_chunks, vec![put.chunk_refs[1].clone()]);
    assert_eq!(std::fs::read(&chunk_path).expect("chunk"), b"bbbb");
    assert_eq!(crate::blocks::read_object(&dest, &put.manifest_ref).expect("read").bytes, OBJECT);
    let repairs = torn_repairs(&dest).iter().map(repair_text).collect::<Vec<_>>();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    assert!(repair_naming(&repairs, &put.chunk_refs[1]).contains("<torn-length 2>"));
}

#[test]
fn iroh_fetch_repairs_torn_destination_members_and_denies_other_short_bytes() {
    // r[verify molten.chunk_store.torn_member_repair]
    let source = workspace("chunk-torn-fetch-source");
    let iroh = workspace("chunk-torn-fetch-blobs");
    let dest = workspace("chunk-torn-fetch-dest");
    let put = crate::blocks::put_bytes(&source, "artifact", OBJECT, 4).expect("put source");
    let published = crate::blocks::publish_iroh_blobs(&source, &iroh, crate::blocks::IrohPublishRequest {
        manifest_ref: &put.manifest_ref,
        node: "node:test",
    })
    .expect("publish");
    let fetch = || {
        crate::blocks::fetch_iroh_blobs(&iroh, &dest, crate::blocks::IrohFetchRequest {
            ticket: &published.ticket,
            expected_manifest_ref: Some(&put.manifest_ref),
            peer: "peer:test",
        })
    };
    fetch().expect("first fetch");
    let manifest_path = member_file(&dest, MemberDir::Manifests, &put.manifest_ref);
    let chunk_path = member_file(&dest, MemberDir::Chunks, &put.chunk_refs[2]);
    std::fs::write(&manifest_path, b"").expect("tear manifest");
    std::fs::write(&chunk_path, b"cc").expect("tear chunk");
    let refetched = fetch().expect("repairing fetch");
    assert_eq!(refetched.fetched_chunks, vec![put.chunk_refs[2].clone()]);
    assert_eq!(crate::blocks::read_object(&dest, &put.manifest_ref).expect("read").bytes, OBJECT);
    let repairs = torn_repairs(&dest).iter().map(repair_text).collect::<Vec<_>>();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    assert!(repair_naming(&repairs, &put.manifest_ref).contains("<torn-length 0>"));
    assert!(repair_naming(&repairs, &put.chunk_refs[2]).contains("<torn-length 2>"));

    std::fs::write(&chunk_path, b"zz").expect("short foreign chunk");
    fetch().expect_err("short bytes that are not a prefix are denied");
    assert_eq!(std::fs::read(&chunk_path).expect("chunk"), b"zz", "a denied member is left as found");
}

#[test]
fn put_denies_members_that_are_not_a_torn_prefix() {
    // r[verify molten.chunk_store.torn_member_repair]
    let root = workspace("chunk-torn-deny");
    let first = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("first put");
    let chunk_path = member_file(&root, MemberDir::Chunks, &first.chunk_refs[1]);
    for seeded in [b"bbbz".as_slice(), b"zz", b"\0\0\0\0", b"bbbbb"] {
        std::fs::write(&chunk_path, seeded).expect("seed chunk");
        let error = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect_err("corrupt chunk denied");
        assert!(error.to_string().contains("chunk store content path"), "{error}");
        assert_eq!(std::fs::read(&chunk_path).expect("chunk"), seeded, "a denied member is left as found");
    }
    std::fs::write(&chunk_path, b"bbbb").expect("restore chunk");
    let manifest_path = member_file(&root, MemberDir::Manifests, &first.manifest_ref);
    let other = crate::codec::canonical_bytes(&crate::codec::string("other")).expect("other");
    std::fs::write(&manifest_path, &other).expect("seed manifest");
    let error = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect_err("corrupt manifest denied");
    assert!(error.to_string().contains("contains corrupted bytes hashing to"), "{error}");
    assert_eq!(std::fs::read(&manifest_path).expect("manifest"), other);
    assert!(torn_repairs(&root).is_empty());
}

#[test]
fn reads_do_not_repair_a_torn_chunk() {
    // r[verify molten.chunk_store.torn_member_repair]
    let root = workspace("chunk-torn-read");
    let first = crate::blocks::put_bytes(&root, "artifact", OBJECT, 4).expect("first put");
    let chunk_path = member_file(&root, MemberDir::Chunks, &first.chunk_refs[0]);
    std::fs::write(&chunk_path, b"").expect("tear chunk");
    crate::blocks::read_object(&root, &first.manifest_ref).expect_err("torn read denied");
    crate::blocks::verify_manifest(&root, &first.manifest_ref).expect_err("torn verify denied");
    assert!(std::fs::read(&chunk_path).expect("chunk").is_empty(), "a read leaves the torn member as found");
}

#[test]
fn iroh_publish_repairs_torn_blob_members() {
    // r[verify molten.chunk_store.torn_member_repair]
    let source = workspace("chunk-torn-iroh-source");
    let iroh = workspace("chunk-torn-iroh-blobs");
    let put = crate::blocks::put_bytes(&source, "artifact", OBJECT, 4).expect("put source");
    let publish_req = crate::blocks::IrohPublishRequest {
        manifest_ref: &put.manifest_ref,
        node: "node:test",
    };
    let published = crate::blocks::publish_iroh_blobs(&source, &iroh, publish_req).expect("publish");
    let blob_path = member_file(&iroh, MemberDir::Blobs, &published.chunk_blob_refs[2]);
    std::fs::write(&blob_path, b"cc").expect("tear blob");

    let republished = crate::blocks::publish_iroh_blobs(&source, &iroh, publish_req).expect("republish");
    assert_eq!(republished.chunk_blob_refs, published.chunk_blob_refs);
    assert_eq!(std::fs::read(&blob_path).expect("blob"), b"cccc");
    let repairs = torn_repairs(&source).iter().map(repair_text).collect::<Vec<_>>();
    assert_eq!(repairs.len(), 1, "{repairs:?}");
    assert!(repair_naming(&repairs, &published.chunk_blob_refs[2]).contains("<torn-length 2>"));
    assert_only_members(&iroh.join("blobs"));

    std::fs::write(&blob_path, b"cccz").expect("corrupt blob");
    let error = crate::blocks::publish_iroh_blobs(&source, &iroh, publish_req).expect_err("corrupt blob denied");
    assert!(error.to_string().contains("immutable blob path"), "{error}");
}

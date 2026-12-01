//! Atomic replacement through `DirectoryRoot::publish`: the leaf moves to a new file, so a reader
//! that opened the previous one keeps a whole document and never shares a file being truncated.

use std::io::Read as _;

const LEAF: &str = "coordination-stop.json";
const PREVIOUS: &[u8] = br#"{"state":"running"}"#;
const NEXT: &[u8] = br#"{"state":"stop-requested"}"#;

fn root_over(dir: &cap_std::fs::Dir) -> crate::node_state::DirectoryRoot {
    crate::node_state::DirectoryRoot::from_dir(dir.try_clone().expect("root capability"))
}

fn leaf(name: &str) -> crate::node_state::RelativePath {
    crate::node_state::RelativePath::parse(name).expect("leaf path")
}

// r[verify molten.consensus.coordination_stop_publication]
#[test]
fn held_reader_keeps_whole_previous_document_after_publish() {
    let dir = super::tempdir();
    let root = root_over(&dir);
    root.publish(&leaf(LEAF), PREVIOUS).expect("first publication");
    let mut held = dir.open(LEAF).expect("a reader opens the current document");

    root.publish(&leaf(LEAF), NEXT).expect("replacement");

    let mut observed = Vec::new();
    held.read_to_end(&mut observed).expect("held read");
    assert_eq!(observed, PREVIOUS, "the reader's file was never truncated or rewritten");
    assert_eq!(dir.read(LEAF).expect("published leaf"), NEXT);
    assert!(super::stages(&dir).is_empty(), "{:?}", super::stages(&dir));
}

// r[verify molten.consensus.coordination_stop_publication]
#[cfg(unix)]
#[test]
fn publish_refuses_symlink_leaf_and_oversized_document() {
    let dir = super::tempdir();
    let root = root_over(&dir);
    cap_fs_ext::DirExt::symlink(&*dir, "target.json", "linked.json").expect("symlink leaf");
    assert!(root.publish(&leaf("linked.json"), NEXT).is_err(), "a symlink leaf is refused");
    assert!(dir.symlink_metadata("target.json").is_err(), "nothing is written through the link");

    root.publish(&leaf(LEAF), PREVIOUS).expect("bounded publication");
    let oversized = vec![b' '; usize::try_from(crate::node_state::MAX_NODE_STATE_FILE_BYTES).expect("bound") + 1];
    assert!(root.publish(&leaf(LEAF), &oversized).is_err(), "an oversized document is refused");
    assert_eq!(dir.read(LEAF).expect("published leaf"), PREVIOUS, "a refused replacement changes nothing");
    assert!(super::stages(&dir).is_empty(), "{:?}", super::stages(&dir));
}

//! A publication interrupted between its synchronized stage and its commit, where a power cut
//! leaves an in-place write already truncated: the leaf keeps its previous whole content or stays
//! absent, and the next publication of the leaf sweeps the stage left behind.

const LEAF: &str = "node.lock.preserves";
const PREVIOUS: &[u8] = b"<node-control-lock-v2 previous>";
const NEXT: &[u8] = b"<node-control-lock-v2 next>";

/// Interrupts every publication of `LEAF` on this thread until dropped.
struct Cut;

impl Cut {
    fn install() -> Self {
        crate::node_state::publication_seam::set_interrupt(|name| name == LEAF);
        Self
    }
}

impl Drop for Cut {
    fn drop(&mut self) {
        crate::node_state::publication_seam::clear_interrupt();
    }
}

fn root_over(dir: &cap_std::fs::Dir) -> crate::node_state::DirectoryRoot {
    crate::node_state::DirectoryRoot::from_dir(dir.try_clone().expect("root capability"))
}

fn leaf() -> crate::node_state::RelativePath {
    crate::node_state::RelativePath::parse(LEAF).expect("leaf path")
}

// r[verify molten.node.restart_record_publication]
#[test]
fn an_interrupted_replacement_keeps_the_previous_record_whole() {
    let dir = super::tempdir();
    let root = root_over(&dir);
    root.publish(&leaf(), PREVIOUS).expect("previous record");
    {
        let _cut = Cut::install();
        let error = root.publish(&leaf(), NEXT).expect_err("interrupted replacement");
        assert!(error.to_string().contains("interrupted before commit"), "{error}");
    }
    assert_eq!(dir.read(LEAF).expect("record after the cut"), PREVIOUS);
    assert_eq!(super::stages(&dir).len(), 1, "the cut leaves its stage, which readers never see");

    root.publish(&leaf(), NEXT).expect("next publication");
    assert_eq!(dir.read(LEAF).expect("next record"), NEXT);
    assert!(super::stages(&dir).is_empty(), "{:?}", super::stages(&dir));
}

// r[verify molten.node.restart_record_publication]
#[test]
fn an_interrupted_creation_leaves_no_record_and_a_created_record_is_never_replaced() {
    let dir = super::tempdir();
    let root = root_over(&dir);
    {
        let _cut = Cut::install();
        root.publish_new(&leaf(), PREVIOUS).expect_err("interrupted creation");
    }
    assert!(!root.try_exists(&leaf()).expect("leaf lookup"), "absent, never empty");

    root.publish_new(&leaf(), PREVIOUS).expect("creation");
    let refused = root.publish_new(&leaf(), NEXT).expect_err("an existing record is not replaced");
    assert!(refused.to_string().contains("already exists"), "{refused}");
    assert_eq!(dir.read(LEAF).expect("created record"), PREVIOUS);
    assert!(super::stages(&dir).is_empty(), "{:?}", super::stages(&dir));
}

// r[verify molten.testing.nixos_vm_fault_injection.storage_state_faults]
#[cfg(unix)]
#[test]
fn a_denied_open_reports_the_typed_denial_and_creates_nothing() {
    use cap_std::fs::PermissionsExt;
    let dir = super::tempdir();
    let root = root_over(&dir);
    let health = crate::node_state::RelativePath::parse("health-receipt.preserves").expect("health path");
    dir.set_permissions(".", cap_std::fs::Permissions::from_mode(0o500)).expect("deny directory writes");
    let result = root.publish(&health, PREVIOUS);
    dir.set_permissions(".", cap_std::fs::Permissions::from_mode(0o700))
        .expect("restore test-owned root");
    let status = std::fs::read_to_string("/proc/self/status").expect("process status");
    let is_root = status.lines().any(|line| line.starts_with("Uid:") && line.split_whitespace().nth(2) == Some("0"));
    if is_root && result.is_ok() {
        // Root may bypass mode bits; that path is not an observed denial.
        return;
    }
    assert!(
        matches!(
            &result,
            Err(crate::error::Failure::NodeStateWriteOpenDenied { path, errno: 13 }) if path == "health-receipt.preserves"
        ),
        "{result:?}"
    );
    assert_eq!(dir.entries().expect("entries").count(), 0, "no lock, stage or leaf is left");
}

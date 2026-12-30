#[path = "retention/base.rs"]
mod base;
#[path = "retention/lifecycle.rs"]
mod lifecycle;
#[path = "retention/clearance.rs"]
mod reclaim;
#[path = "retention/audit.rs"]
mod verify;

use self::base::*;
use self::lifecycle::*;
use self::reclaim::*;
use self::verify::*;
use crate::tests::*;

#[test]
fn cli_retention_commands_work() {
    let dir = temp_dir("retention-cli");
    let fixture = RetentionFixture::new(dir.join("store"));
    define_retention_class(&dir, &fixture);
    admit_retention_authority(&dir, &fixture);
    let clearance = remote_clearance_roundtrip(&dir, &fixture);
    retained_clearance_is_denied(&dir, &fixture, clearance);
    pin_unpin_and_tombstone(&dir, &fixture);
    audit_retention_gc(&dir, &fixture.root);
    run_retention_fixture(&dir);
}

pub(super) struct RetentionFixture {
    pub(super) root: PathBuf,
    pub(super) policy_ref: String,
    pub(super) evidence_ref: String,
    pub(super) authority_ref: String,
    pub(super) owner_ref: String,
    pub(super) object_ref: String,
}

impl RetentionFixture {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            policy_ref: cli_synthetic_ref("retention-policy").expect("policy ref"),
            evidence_ref: cli_synthetic_ref("retention-evidence").expect("evidence ref"),
            authority_ref: cli_synthetic_ref("retention-authority").expect("authority ref"),
            owner_ref: cli_synthetic_ref("retention-owner").expect("owner ref"),
            object_ref: cli_synthetic_ref("retention-object").expect("object ref"),
        }
    }
}

pub(super) struct ClearanceFixture {
    pub(super) request_out: PathBuf,
    pub(super) remote_ref: String,
    pub(super) peer_ref: String,
}

pub const RELEASE_EVIDENCE_SIGNING_PURPOSE: &str = "release-evidence";
pub const RELEASE_PROMOTION_SIGNING_PURPOSE: &str = "release-promotion";
pub const RELEASE_WORKFLOW_STAGE_DOGFOOD: &str = "dogfood";
pub const RELEASE_WORKFLOW_STAGE_BUNDLE_EXPORT: &str = "bundle-export";
pub const RELEASE_WORKFLOW_STAGE_BUNDLE_VERIFY: &str = "bundle-verify";
pub const RELEASE_WORKFLOW_STAGE_SIGNED_MEMBERS: &str = "signed-members";
pub const RELEASE_WORKFLOW_STAGE_PROMOTION: &str = "promotion";
pub const RELEASE_WORKFLOW_STAGE_SIGNED_PROMOTION: &str = "signed-promotion";
pub const RELEASE_WORKFLOW_STAGE_SUMMARY: &str = "summary";
pub const RELEASE_WORKFLOW_STAGE_ARCHIVE_EXPORT: &str = "archive-export";
pub const RELEASE_WORKFLOW_STAGE_ARCHIVE_VERIFY: &str = "archive-verify";
/// Dogfood outputs bind an unqualified fixture source gate, never authenticated Octet evidence.
pub const UNQUALIFIED_FIXTURE_SOURCE_GATE_CHECK: &str = "unqualified-fixture-source-gate";

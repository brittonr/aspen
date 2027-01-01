pub const WORLD_DIFF_RECORD: &str = "world-diff";
pub const WORLD_MERGE_PLAN_RECORD: &str = "world-merge-plan";
pub const WORLD_MERGE_CONFLICT_RECORD: &str = "world-merge-conflict";
pub const WORLD_MERGE_RESULT_RECORD: &str = "world-merge-result";
pub(super) const WORLD_MERGE_GENERATED_ROOT_RECORD: &str = "world-merge-generated-root";
const WORLD_MERGE_NON_CLAIM_COUNT: usize = 7;

pub const WORLD_MERGE_NON_CLAIMS: [&str; WORLD_MERGE_NON_CLAIM_COUNT] = [
    "diff-does-not-grant-merge-authority",
    "schema-compatibility-does-not-prove-semantic-equivalence",
    "handler-identity-does-not-prove-handler-correctness",
    "migration-planning-does-not-prove-migrated-data-correctness",
    "conflict-identity-does-not-select-a-winner",
    "merge-publication-does-not-move-a-branch-head",
    "merge-receipt-does-not-prove-release-eligibility",
];

#[derive(Debug, Clone)]
pub struct CanonicalJoinDiff {
    pub report_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalJoinPlan {
    pub plan_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalJoinConflict {
    pub conflict_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalJoinResult {
    pub result_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct JoinResultInput<'a> {
    pub plan: &'a molten_core::world_merge::JoinPlan,
    pub result_commit: Option<&'a molten_core::world_commit::WorldCommitRef>,
    pub output_roots: &'a [molten_core::world_commit::RevisionRootRef],
    pub authority_ref: &'a str,
    pub decision: &'a str,
    pub issues: &'a [String],
}

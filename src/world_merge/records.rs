use molten_core::world_commit::WorldCommitRef;
use molten_core::world_commit::WorldRootRef;
use molten_core::world_merge::WORLD_DIFF_SCHEMA;
use molten_core::world_merge::WORLD_MERGE_CONFLICT_SCHEMA;
use molten_core::world_merge::WORLD_MERGE_PLAN_SCHEMA;
use molten_core::world_merge::WORLD_MERGE_RESULT_SCHEMA;
use molten_core::world_merge::WorldDiffReport;
use molten_core::world_merge::WorldMergeConflict;
use molten_core::world_merge::WorldMergeOutput;
use molten_core::world_merge::WorldMergePlan;
use molten_core::world_merge::WorldMergedRoot;
use molten_core::world_merge::WorldMigrationEvidence;
use preserves::IOValue;

use crate::failures::Failure;
use crate::failures::Result;

pub const WORLD_DIFF_RECORD: &str = "world-diff";
pub const WORLD_MERGE_PLAN_RECORD: &str = "world-merge-plan";
pub const WORLD_MERGE_CONFLICT_RECORD: &str = "world-merge-conflict";
pub const WORLD_MERGE_RESULT_RECORD: &str = "world-merge-result";
const WORLD_MERGE_GENERATED_ROOT_RECORD: &str = "world-merge-generated-root";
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
pub struct CanonicalWorldDiff {
    pub report_ref: String,
    pub value: IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergePlan {
    pub plan_ref: String,
    pub value: IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergeConflict {
    pub conflict_ref: String,
    pub value: IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergeResult {
    pub result_ref: String,
    pub value: IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WorldMergeResultInput<'a> {
    pub plan: &'a WorldMergePlan,
    pub result_commit: Option<&'a WorldCommitRef>,
    pub output_roots: &'a [WorldRootRef],
    pub authority_ref: &'a str,
    pub decision: &'a str,
    pub issues: &'a [String],
}

pub fn canonical_world_diff(report: &WorldDiffReport) -> Result<CanonicalWorldDiff> {
    let roots = report
        .roots
        .iter()
        .map(|root| {
            crate::codec::record("root-diff", vec![
                crate::codec::string(root.kind.as_str()),
                crate::codec::string(root.class.as_str()),
            ])
        })
        .collect();
    let value = crate::codec::record(WORLD_DIFF_RECORD, vec![
        crate::codec::string(WORLD_DIFF_SCHEMA),
        field("base-head", crate::codec::string(report.base_head.as_str())),
        field("source-heads", refs(report.source_heads.iter().map(WorldCommitRef::as_str))),
        field("roots", crate::codec::sequence(roots)),
        non_claims(),
    ]);
    canonical_diff(value)
}

pub fn canonical_world_merge_plan(plan: &WorldMergePlan) -> Result<CanonicalWorldMergePlan> {
    let outputs = plan.outputs.iter().map(output_value).collect();
    let conflicts = plan.conflicts.iter().map(conflict_value).collect();
    let migrations = plan.migrations.iter().map(migration_value).collect();
    let value = crate::codec::record(WORLD_MERGE_PLAN_RECORD, vec![
        crate::codec::string(WORLD_MERGE_PLAN_SCHEMA),
        field("plan-ref", crate::codec::string(plan.plan_ref.as_str())),
        field("base-head", crate::codec::string(plan.base_head.as_str())),
        field("source-heads", refs(plan.source_heads.iter().map(WorldCommitRef::as_str))),
        field("migrations", crate::codec::sequence(migrations)),
        field("outputs", crate::codec::sequence(outputs)),
        field("conflicts", crate::codec::sequence(conflicts)),
        non_claims(),
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergePlan {
        plan_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_world_merge_conflict(
    plan: &WorldMergePlan,
    conflict: &WorldMergeConflict,
) -> Result<CanonicalWorldMergeConflict> {
    let value = crate::codec::record(WORLD_MERGE_CONFLICT_RECORD, vec![
        crate::codec::string(WORLD_MERGE_CONFLICT_SCHEMA),
        field("plan-ref", crate::codec::string(plan.plan_ref.as_str())),
        field("root-kind", crate::codec::string(conflict.kind.as_str())),
        field(
            "key",
            conflict.key.as_deref().map_or_else(
                || crate::codec::record("none", Vec::new()),
                |key| crate::codec::record("some", vec![crate::codec::string(key)]),
            ),
        ),
        field("code", crate::codec::string(conflict.code)),
        non_claims(),
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergeConflict {
        conflict_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_generated_world_root(output: &WorldMergedRoot) -> Result<(WorldRootRef, Vec<u8>)> {
    let WorldMergeOutput::Generated(generated) = &output.output else {
        return Err(Failure::invalid_harness("merge output is not generated data"));
    };
    let mut entries = generated.values.iter().collect::<Vec<_>>();
    entries.sort_by(|left, right| left.0.cmp(right.0));
    let entries = entries
        .into_iter()
        .map(|(key, value)| crate::codec::record("entry", vec![crate::codec::string(key), bytes_value(value)]))
        .collect();
    let value = crate::codec::record(WORLD_MERGE_GENERATED_ROOT_RECORD, vec![
        crate::codec::string(WORLD_MERGE_RESULT_SCHEMA),
        field("root-kind", crate::codec::string(output.kind.as_str())),
        field("schema-ref", crate::codec::string(generated.schema.as_str())),
        field("entries", crate::codec::sequence(entries)),
        field(
            "handler-bytes",
            generated.bytes.as_ref().map_or_else(
                || crate::codec::record("none", Vec::new()),
                |bytes| crate::codec::record("some", vec![bytes_value(bytes)]),
            ),
        ),
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    let root = WorldRootRef::parse(output.kind, crate::codec::content_ref_from_bytes(&bytes))
        .map_err(|error| Failure::invalid_harness(format!("generated root identity failed: {error:?}")))?;
    Ok((root, bytes))
}

pub fn canonical_world_merge_result(input: &WorldMergeResultInput<'_>) -> Result<CanonicalWorldMergeResult> {
    let value = crate::codec::record(WORLD_MERGE_RESULT_RECORD, vec![
        crate::codec::string(WORLD_MERGE_RESULT_SCHEMA),
        field("decision", crate::codec::string(input.decision)),
        field("plan-ref", crate::codec::string(input.plan.plan_ref.as_str())),
        field("result-commit", crate::codec::optional_ref_value(input.result_commit.map(WorldCommitRef::as_str))),
        field("output-roots", refs(input.output_roots.iter().map(WorldRootRef::as_str))),
        field("authority-ref", crate::codec::string(input.authority_ref)),
        field("issues", crate::codec::sequence(input.issues.iter().map(crate::codec::string).collect())),
        non_claims(),
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergeResult {
        result_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

fn canonical_diff(value: IOValue) -> Result<CanonicalWorldDiff> {
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldDiff {
        report_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

fn migration_value(evidence: &WorldMigrationEvidence) -> IOValue {
    let conversion = evidence.conversion();
    let binding = conversion.binding();
    crate::codec::record("merge-migration", vec![
        field("conversion-ref", crate::codec::string(conversion.conversion_ref())),
        field("kind", crate::codec::string(conversion.kind().as_str())),
        field("side", crate::codec::string(conversion.side().as_str())),
        field("original-root", crate::codec::string(conversion.original_root().as_str())),
        field("source-schema", crate::codec::string(binding.source_schema.as_str())),
        field("source-ref", crate::codec::string(conversion.source_ref())),
        field("target-schema", crate::codec::string(binding.target_schema.as_str())),
        field("migration-plan", crate::codec::string(binding.plan_ref.as_str())),
        field("migration-profile", crate::codec::string(&binding.profile_id)),
        field("max-output-bytes", crate::codec::u64_value(conversion.max_output_bytes())),
        field("result-ref", crate::codec::string(evidence.result_ref())),
    ])
}

fn output_value(output: &WorldMergedRoot) -> IOValue {
    let case = match &output.output {
        WorldMergeOutput::Absent => crate::codec::record("absent", Vec::new()),
        WorldMergeOutput::Selected(root) => crate::codec::record("selected", vec![crate::codec::string(root.as_str())]),
        WorldMergeOutput::Generated(generated) => {
            crate::codec::record("generated", vec![crate::codec::string(generated.schema.as_str())])
        }
    };
    crate::codec::record("merge-output", vec![crate::codec::string(output.kind.as_str()), case])
}

fn conflict_value(conflict: &WorldMergeConflict) -> IOValue {
    crate::codec::record("merge-conflict", vec![
        crate::codec::string(conflict.kind.as_str()),
        conflict.key.as_deref().map_or_else(
            || crate::codec::record("none", Vec::new()),
            |key| crate::codec::record("some", vec![crate::codec::string(key)]),
        ),
        crate::codec::string(conflict.code),
    ])
}

fn bytes_value(bytes: &[u8]) -> IOValue {
    crate::codec::sequence(bytes.iter().map(|byte| crate::codec::u64_value(u64::from(*byte))).collect())
}

fn field(label: &'static str, value: IOValue) -> IOValue {
    crate::codec::record(label, vec![value])
}

fn refs<'a>(values: impl Iterator<Item = &'a str>) -> IOValue {
    crate::codec::sequence(values.map(crate::codec::string).collect())
}

fn non_claims() -> IOValue {
    field(
        "non-claims",
        crate::codec::sequence(WORLD_MERGE_NON_CLAIMS.iter().map(crate::codec::string).collect()),
    )
}

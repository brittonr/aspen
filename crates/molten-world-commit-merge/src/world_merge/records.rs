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
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergePlan {
    pub plan_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergeConflict {
    pub conflict_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldMergeResult {
    pub result_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WorldMergeResultInput<'a> {
    pub plan: &'a molten_core::world_merge::WorldMergePlan,
    pub result_commit: Option<&'a molten_core::world_commit::WorldCommitRef>,
    pub output_roots: &'a [molten_core::world_commit::WorldRootRef],
    pub authority_ref: &'a str,
    pub decision: &'a str,
    pub issues: &'a [String],
}

pub fn canonical_world_diff(
    report: &molten_core::world_merge::WorldDiffReport,
) -> molten_node_host::error::Result<CanonicalWorldDiff> {
    let roots = report
        .roots
        .iter()
        .map(|root| {
            molten_preserves_shell::record("root-diff", vec![
                molten_preserves_shell::string(root.kind.as_str()),
                molten_preserves_shell::string(root.class.as_str()),
            ])
        })
        .collect();
    let value = molten_preserves_shell::record(WORLD_DIFF_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_merge::WORLD_DIFF_SCHEMA),
        field("base-head", molten_preserves_shell::string(report.base_head.as_str())),
        field(
            "source-heads",
            refs(report.source_heads.iter().map(molten_core::world_commit::WorldCommitRef::as_str)),
        ),
        field("roots", molten_preserves_shell::sequence(roots)),
        non_claims(),
    ]);
    canonical_diff(value)
}

pub fn canonical_world_merge_plan(
    plan: &molten_core::world_merge::WorldMergePlan,
) -> molten_node_host::error::Result<CanonicalWorldMergePlan> {
    let outputs = plan.outputs.iter().map(output_value).collect();
    let conflicts = plan.conflicts.iter().map(conflict_value).collect();
    let migrations = plan.migrations.iter().map(migration_value).collect();
    let value = molten_preserves_shell::record(WORLD_MERGE_PLAN_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_merge::WORLD_MERGE_PLAN_SCHEMA),
        field("plan-ref", molten_preserves_shell::string(plan.plan_ref.as_str())),
        field("base-head", molten_preserves_shell::string(plan.base_head.as_str())),
        field(
            "source-heads",
            refs(plan.source_heads.iter().map(molten_core::world_commit::WorldCommitRef::as_str)),
        ),
        field("migrations", molten_preserves_shell::sequence(migrations)),
        field("outputs", molten_preserves_shell::sequence(outputs)),
        field("conflicts", molten_preserves_shell::sequence(conflicts)),
        non_claims(),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergePlan {
        plan_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_world_merge_conflict(
    plan: &molten_core::world_merge::WorldMergePlan,
    conflict: &molten_core::world_merge::WorldMergeConflict,
) -> molten_node_host::error::Result<CanonicalWorldMergeConflict> {
    let value = molten_preserves_shell::record(WORLD_MERGE_CONFLICT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_merge::WORLD_MERGE_CONFLICT_SCHEMA),
        field("plan-ref", molten_preserves_shell::string(plan.plan_ref.as_str())),
        field("root-kind", molten_preserves_shell::string(conflict.kind.as_str())),
        field(
            "key",
            conflict.key.as_deref().map_or_else(
                || molten_preserves_shell::record("none", Vec::new()),
                |key| molten_preserves_shell::record("some", vec![molten_preserves_shell::string(key)]),
            ),
        ),
        field("code", molten_preserves_shell::string(conflict.code)),
        non_claims(),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergeConflict {
        conflict_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_generated_world_root(
    output: &molten_core::world_merge::WorldMergedRoot,
) -> molten_node_host::error::Result<(molten_core::world_commit::WorldRootRef, Vec<u8>)> {
    let molten_core::world_merge::WorldMergeOutput::Generated(generated) = &output.output else {
        return Err(molten_node_host::error::Failure::invalid_harness("merge output is not generated data"));
    };
    let mut entries = generated.values.iter().collect::<Vec<_>>();
    entries.sort_by(|left, right| left.0.cmp(right.0));
    let entries = entries
        .into_iter()
        .map(|(key, value)| {
            molten_preserves_shell::record("entry", vec![molten_preserves_shell::string(key), bytes_value(value)])
        })
        .collect();
    let value = molten_preserves_shell::record(WORLD_MERGE_GENERATED_ROOT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_merge::WORLD_MERGE_RESULT_SCHEMA),
        field("root-kind", molten_preserves_shell::string(output.kind.as_str())),
        field("schema-ref", molten_preserves_shell::string(generated.schema.as_str())),
        field("entries", molten_preserves_shell::sequence(entries)),
        field(
            "handler-bytes",
            generated.bytes.as_ref().map_or_else(
                || molten_preserves_shell::record("none", Vec::new()),
                |bytes| molten_preserves_shell::record("some", vec![bytes_value(bytes)]),
            ),
        ),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let root = molten_core::world_commit::WorldRootRef::parse(
        output.kind,
        molten_preserves_shell::content_ref_from_bytes(&bytes),
    )
    .map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("generated root identity failed: {error:?}"))
    })?;
    Ok((root, bytes))
}

pub fn canonical_world_merge_result(
    input: &WorldMergeResultInput<'_>,
) -> molten_node_host::error::Result<CanonicalWorldMergeResult> {
    let value = molten_preserves_shell::record(WORLD_MERGE_RESULT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_merge::WORLD_MERGE_RESULT_SCHEMA),
        field("decision", molten_preserves_shell::string(input.decision)),
        field("plan-ref", molten_preserves_shell::string(input.plan.plan_ref.as_str())),
        field(
            "result-commit",
            molten_preserves_shell::optional_ref_value(
                input.result_commit.map(molten_core::world_commit::WorldCommitRef::as_str),
            ),
        ),
        field("output-roots", refs(input.output_roots.iter().map(molten_core::world_commit::WorldRootRef::as_str))),
        field("authority-ref", molten_preserves_shell::string(input.authority_ref)),
        field(
            "issues",
            molten_preserves_shell::sequence(input.issues.iter().map(molten_preserves_shell::string).collect()),
        ),
        non_claims(),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldMergeResult {
        result_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

fn canonical_diff(value: preserves::IOValue) -> molten_node_host::error::Result<CanonicalWorldDiff> {
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldDiff {
        report_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

fn migration_value(evidence: &molten_core::world_merge::WorldMigrationEvidence) -> preserves::IOValue {
    let conversion = evidence.conversion();
    let binding = conversion.binding();
    molten_preserves_shell::record("merge-migration", vec![
        field("conversion-ref", molten_preserves_shell::string(conversion.conversion_ref())),
        field("kind", molten_preserves_shell::string(conversion.kind().as_str())),
        field("side", molten_preserves_shell::string(conversion.side().as_str())),
        field("original-root", molten_preserves_shell::string(conversion.original_root().as_str())),
        field("source-schema", molten_preserves_shell::string(binding.source_schema.as_str())),
        field("source-ref", molten_preserves_shell::string(conversion.source_ref())),
        field("target-schema", molten_preserves_shell::string(binding.target_schema.as_str())),
        field("migration-plan", molten_preserves_shell::string(binding.plan_ref.as_str())),
        field("migration-profile", molten_preserves_shell::string(&binding.profile_id)),
        field("max-output-bytes", molten_preserves_shell::u64_value(conversion.max_output_bytes())),
        field("result-ref", molten_preserves_shell::string(evidence.result_ref())),
    ])
}

fn output_value(output: &molten_core::world_merge::WorldMergedRoot) -> preserves::IOValue {
    let case = match &output.output {
        molten_core::world_merge::WorldMergeOutput::Absent => molten_preserves_shell::record("absent", Vec::new()),
        molten_core::world_merge::WorldMergeOutput::Selected(root) => {
            molten_preserves_shell::record("selected", vec![molten_preserves_shell::string(root.as_str())])
        }
        molten_core::world_merge::WorldMergeOutput::Generated(generated) => {
            molten_preserves_shell::record("generated", vec![molten_preserves_shell::string(generated.schema.as_str())])
        }
    };
    molten_preserves_shell::record("merge-output", vec![molten_preserves_shell::string(output.kind.as_str()), case])
}

fn conflict_value(conflict: &molten_core::world_merge::WorldMergeConflict) -> preserves::IOValue {
    molten_preserves_shell::record("merge-conflict", vec![
        molten_preserves_shell::string(conflict.kind.as_str()),
        conflict.key.as_deref().map_or_else(
            || molten_preserves_shell::record("none", Vec::new()),
            |key| molten_preserves_shell::record("some", vec![molten_preserves_shell::string(key)]),
        ),
        molten_preserves_shell::string(conflict.code),
    ])
}

fn bytes_value(bytes: &[u8]) -> preserves::IOValue {
    molten_preserves_shell::sequence(
        bytes.iter().map(|byte| molten_preserves_shell::u64_value(u64::from(*byte))).collect(),
    )
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

fn refs<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.map(molten_preserves_shell::string).collect())
}

fn non_claims() -> preserves::IOValue {
    field(
        "non-claims",
        molten_preserves_shell::sequence(WORLD_MERGE_NON_CLAIMS.iter().map(molten_preserves_shell::string).collect()),
    )
}

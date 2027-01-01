use super::references::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRootDiff {
    pub kind: crate::world_commit::RootKind,
    pub class: super::inputs::JoinRootDiffClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinDiffReport {
    pub base_head: crate::world_commit::WorldCommitRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
    pub roots: Vec<JoinRootDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinConflict {
    pub kind: crate::world_commit::RootKind,
    pub key: Option<String>,
    pub code: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinGenerated {
    pub schema: WorldMergeSchemaRef,
    pub values: alloc::collections::BTreeMap<String, Vec<u8>>,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum JoinOutput {
    Absent,
    Selected(crate::world_commit::RevisionRootRef),
    Generated(JoinGenerated),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinMergedRoot {
    pub kind: crate::world_commit::RootKind,
    pub output: JoinOutput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinPlan {
    pub plan_ref: WorldMergePlanRef,
    pub base_head: crate::world_commit::WorldCommitRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
    pub outputs: Vec<JoinMergedRoot>,
    pub conflicts: Vec<JoinConflict>,
    pub migrations: Vec<super::super::JoinEvolutionEvidence>,
    pub(crate) original_request_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum JoinIssue {
    InvalidBounds(&'static str),
    MissingBase,
    AmbiguousBase,
    SourceCountInvalid,
    DuplicateSource,
    DuplicateRoot,
    RootLimitExceeded,
    KeyLimitExceeded,
    ValueLimitExceeded,
    ConflictLimitExceeded,
    UnavailableRoot(crate::world_commit::RootKind),
    IncompatibleSchema(crate::world_commit::RootKind),
    MigrationRequired(crate::world_commit::RootKind),
    MigrationMismatch(crate::world_commit::RootKind),
    MigrationProfileInvalid(crate::world_commit::RootKind),
    MigrationResultMismatch(crate::world_commit::RootKind),
    MigrationResultMalformed(crate::world_commit::RootKind),
    MigrationResultOversized {
        kind: crate::world_commit::RootKind,
        actual: u64,
        maximum: u64,
    },
    MigrationResultMissing(crate::world_commit::RootKind),
    MigrationResultUnexpected,
    UnsupportedAbsence(crate::world_commit::RootKind),
    MissingOutputSchema(crate::world_commit::RootKind),
    PlanIdentityMismatch,
    MigrationSourceMalformed(crate::world_commit::RootKind),
    RuntimeSensitiveRoot(crate::world_commit::RootKind),
    ModeNotDeclared(crate::world_commit::RootKind),
    HandlerMissing(crate::world_commit::RootKind),
    HandlerMismatch(crate::world_commit::RootKind),
    HandlerInputSchemaMismatch(crate::world_commit::RootKind),
    HandlerEffectRequested(crate::world_commit::RootKind),
    HandlerFailed(crate::world_commit::RootKind),
}

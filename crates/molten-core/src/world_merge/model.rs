#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const WORLD_DIFF_SCHEMA: &str = "molten.world-diff.v1";
pub const WORLD_MERGE_PLAN_SCHEMA: &str = "molten.world-merge-plan.v3";
pub const WORLD_MERGE_CONFLICT_SCHEMA: &str = "molten.world-merge-conflict.v1";
pub const WORLD_MERGE_RESULT_SCHEMA: &str = "molten.world-merge-result.v1";
pub const MAX_WORLD_MERGE_ROOTS: u32 = 32;
pub const MAX_WORLD_MERGE_KEYS: u32 = 4_096;
pub const MAX_WORLD_MERGE_VALUE_BYTES: u64 = 1_048_576;
pub const MAX_WORLD_MERGE_CONFLICTS: u32 = 256;

macro_rules! digest_reference {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, JoinReferenceError> {
                let value = value.into();
                validate_digest_reference(&value)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

digest_reference!(WorldMergeProfileRef);
digest_reference!(WorldMergeSchemaRef);
digest_reference!(WorldMigrationPlanRef);
digest_reference!(WorldMergeHandlerRef);
digest_reference!(WorldMergePolicyRef);
digest_reference!(WorldMergePlanRef);
digest_reference!(WorldMergeConflictRef);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum JoinRootDiffClass {
    Equal,
    Changed,
    Absent,
    Unavailable,
    Incompatible,
    ProfileExcluded,
}

impl JoinRootDiffClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Changed => "changed",
            Self::Absent => "absent",
            Self::Unavailable => "unavailable",
            Self::Incompatible => "incompatible",
            Self::ProfileExcluded => "profile-excluded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum JoinMode {
    IdenticalOnly,
    AncestorReplacement,
    KeyedDurableValues,
    ApplicationHandler,
}

impl JoinMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IdenticalOnly => "identical-only",
            Self::AncestorReplacement => "ancestor-replacement",
            Self::KeyedDurableValues => "keyed-durable-values",
            Self::ApplicationHandler => "application-handler",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinBounds {
    pub max_roots: u32,
    pub max_keys: u32,
    pub max_value_bytes: u64,
    pub max_conflicts: u32,
}

impl JoinBounds {
    pub const fn standard() -> Self {
        Self {
            max_roots: MAX_WORLD_MERGE_ROOTS,
            max_keys: MAX_WORLD_MERGE_KEYS,
            max_value_bytes: MAX_WORLD_MERGE_VALUE_BYTES,
            max_conflicts: MAX_WORLD_MERGE_CONFLICTS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinValue {
    pub root: Option<crate::world_commit::RevisionRootRef>,
    pub schema_ref: Option<WorldMergeSchemaRef>,
    pub available: bool,
    pub canonical_bytes: Option<Vec<u8>>,
    pub keyed_values: alloc::collections::BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRootInput {
    pub kind: crate::world_commit::RootKind,
    pub base: JoinValue,
    pub left: JoinValue,
    pub right: JoinValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinMigrationBinding {
    pub plan_ref: WorldMigrationPlanRef,
    pub profile_id: String,
    pub source_schema: WorldMergeSchemaRef,
    pub target_schema: WorldMergeSchemaRef,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinApplicationHandlerProfile {
    pub handler_ref: WorldMergeHandlerRef,
    pub behavior_ref: WorldMergeHandlerRef,
    pub input_schema: WorldMergeSchemaRef,
    pub output_schema: WorldMergeSchemaRef,
    pub policy_ref: WorldMergePolicyRef,
    pub max_output_bytes: u64,
    pub pure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinProfile {
    pub profile_ref: WorldMergeProfileRef,
    pub policy_ref: WorldMergePolicyRef,
    pub root_modes: alloc::collections::BTreeMap<crate::world_commit::RootKind, JoinMode>,
    pub migrations: alloc::collections::BTreeMap<crate::world_commit::RootKind, JoinMigrationBinding>,
    pub handlers: alloc::collections::BTreeMap<crate::world_commit::RootKind, JoinApplicationHandlerProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRequest {
    pub base_head: crate::world_commit::WorldCommitRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
    pub common_ancestor_verified: bool,
    pub common_ancestor_ambiguous: bool,
    pub roots: Vec<JoinRootInput>,
    pub profile: JoinProfile,
    pub bounds: JoinBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRootDiff {
    pub kind: crate::world_commit::RootKind,
    pub class: JoinRootDiffClass,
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
    pub migrations: Vec<super::JoinEvolutionEvidence>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinReferenceError {
    InvalidDigest,
}

impl core::fmt::Display for JoinReferenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl core::error::Error for JoinReferenceError {}

fn validate_digest_reference(value: &str) -> Result<(), JoinReferenceError> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let digest = value.strip_prefix(BLAKE3_PREFIX).ok_or(JoinReferenceError::InvalidDigest)?;
    if digest.len() != BLAKE3_HEX_LENGTH
        || !digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(JoinReferenceError::InvalidDigest);
    }
    Ok(())
}

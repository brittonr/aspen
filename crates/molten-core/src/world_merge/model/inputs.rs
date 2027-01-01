use super::references::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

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
    pub bounds: super::constants::JoinBounds,
}

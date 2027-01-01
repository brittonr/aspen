#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod admission;
pub(super) mod identity;
pub(super) mod preparation;
mod result;

pub use admission::admit_join_migrations;
pub use result::validate_join_evolution_outcome;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum JoinInputSide {
    Base,
    Left,
    Right,
}

impl JoinInputSide {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn value(self, root: &super::JoinRootInput) -> &super::JoinValue {
        match self {
            Self::Base => &root.base,
            Self::Left => &root.left,
            Self::Right => &root.right,
        }
    }

    fn value_mut(self, root: &mut super::JoinRootInput) -> &mut super::JoinValue {
        match self {
            Self::Base => &mut root.base,
            Self::Left => &mut root.left,
            Self::Right => &mut root.right,
        }
    }
}

/// Constructed only by admission over the original, bounded request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedJoinEvolution {
    kind: crate::world_commit::RootKind,
    side: JoinInputSide,
    binding: super::JoinMigrationBinding,
    original_root: crate::world_commit::RevisionRootRef,
    source_ref: String,
    conversion_ref: String,
    max_output_bytes: u64,
    max_keys: u32,
}

impl AdmittedJoinEvolution {
    pub const fn kind(&self) -> crate::world_commit::RootKind {
        self.kind
    }
    pub const fn side(&self) -> JoinInputSide {
        self.side
    }
    pub fn binding(&self) -> &super::JoinMigrationBinding {
        &self.binding
    }
    pub fn original_root(&self) -> &crate::world_commit::RevisionRootRef {
        &self.original_root
    }
    pub fn source_ref(&self) -> &str {
        &self.source_ref
    }
    pub fn conversion_ref(&self) -> &str {
        &self.conversion_ref
    }
    pub const fn max_output_bytes(&self) -> u64 {
        self.max_output_bytes
    }
}

/// Adapter observation, not admission evidence. All fields are checked by the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinEvolutionResult {
    pub conversion_ref: String,
    pub target_schema: super::WorldMergeSchemaRef,
    pub result_ref: String,
    pub canonical_bytes: Vec<u8>,
    pub keyed_values: alloc::collections::BTreeMap<String, Vec<u8>>,
}

impl JoinEvolutionResult {
    pub fn new(
        conversion: &AdmittedJoinEvolution,
        canonical_bytes: Vec<u8>,
        keyed_values: alloc::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<Self, super::JoinIssue> {
        result::validate_payload(conversion, &canonical_bytes, &keyed_values)?;
        let result_ref = identity::payload_ref(&canonical_bytes, &keyed_values)?;
        Ok(Self {
            conversion_ref: conversion.conversion_ref.clone(),
            target_schema: conversion.binding.target_schema.clone(),
            result_ref,
            canonical_bytes,
            keyed_values,
        })
    }
}

/// Validated bytes cannot be substituted independently of their conversion evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedJoinEvolution {
    evidence: JoinEvolutionEvidence,
    canonical_bytes: Vec<u8>,
    keyed_values: alloc::collections::BTreeMap<String, Vec<u8>>,
}

impl MaterializedJoinEvolution {
    pub fn conversion(&self) -> &AdmittedJoinEvolution {
        &self.evidence.conversion
    }
    pub fn result_ref(&self) -> &str {
        &self.evidence.result_ref
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
    pub fn keyed_values(&self) -> &alloc::collections::BTreeMap<String, Vec<u8>> {
        &self.keyed_values
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinEvolutionEvidence {
    conversion: AdmittedJoinEvolution,
    result_ref: String,
}

impl JoinEvolutionEvidence {
    pub fn conversion(&self) -> &AdmittedJoinEvolution {
        &self.conversion
    }
    pub fn result_ref(&self) -> &str {
        &self.result_ref
    }
}

use super::constants::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const MAX_WORLD_DISTRIBUTION_EVIDENCE_REFS: usize = crate::dag_sync::MAX_DAG_NODES;
pub const WORLD_RETENTION_BINDING_ROOT_CLASS: &str = "world-retention";
pub const WORLD_BINDING_IDENTIFIER_BYTES: usize = 256;
pub const MAX_WORLD_BINDING_EDGES: usize = crate::dag_sync::MAX_DAG_EDGES;
pub const MAX_WORLD_BINDING_PATH_NODES: usize = MAX_WORLD_DISTRIBUTION_OBJECTS;
pub const MAX_WORLD_BINDING_ROOT_CLASSES: usize = 1;
pub const MAX_WORLD_BINDING_ISSUES: usize = MAX_WORLD_DISTRIBUTION_DIAGNOSTICS;

pub fn mesh_non_claims() -> Vec<String> {
    WORLD_DISTRIBUTION_NON_CLAIMS.iter().map(ToString::to_string).collect()
}

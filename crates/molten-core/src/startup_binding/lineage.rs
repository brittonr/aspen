//! Measured closures, each declared by the producer profile that carries it.
//!
//! The runtime binding carries only the candidate's runtime closure. The build attestation carries
//! all six build, compiler and runtime cohorts, including the distinct Octet compiler.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod spec;

pub use spec::*;

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub role: alloc::string::String,
    pub graph_ref: alloc::string::String,
    pub paths: alloc::vec::Vec<alloc::string::String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MeasuredPath {
    pub path: alloc::string::String,
    pub nar_ref: alloc::string::String,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Closure {
    pub schema: alloc::string::String,
    pub graphs: alloc::vec::Vec<Graph>,
    pub paths: alloc::vec::Vec<MeasuredPath>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    Schema,
    MissingGraph,
    GraphMismatch,
    InvalidPath,
    InvalidIdentity,
    IncompletePaths,
    DerivationPath,
    UnlistedReference,
}

/// Requires every declared role and exact union coverage; observed graphs come from actual
/// retained bytes.
pub fn validate(closure: &Closure, observed: &[Graph], profile: &Profile) -> Result<(), Issue> {
    if closure.schema != profile.schema {
        return Err(Issue::Schema);
    }
    if closure.graphs.len() != profile.roles.len() || observed.len() != profile.roles.len() {
        return Err(Issue::MissingGraph);
    }
    let mut union = alloc::collections::BTreeSet::new();
    for (index, role) in profile.roles.iter().enumerate() {
        validate_graph(&closure.graphs[index], &observed[index], role)?;
        for path in &closure.graphs[index].paths {
            if !profile.admits_derivations && path.ends_with(".drv") {
                return Err(Issue::DerivationPath);
            }
            union.insert(path.as_str());
        }
        if union.len() > MAX_PATHS {
            return Err(Issue::IncompletePaths);
        }
    }
    if closure.paths.len() != union.len() {
        return Err(Issue::IncompletePaths);
    }
    for (declared, actual) in closure.paths.iter().zip(union) {
        if declared.path != actual {
            return Err(Issue::IncompletePaths);
        }
        if !super::is_content_ref(&declared.nar_ref) {
            return Err(Issue::InvalidIdentity);
        }
    }
    debug_assert_eq!(closure.graphs.len(), profile.roles.len());
    debug_assert!(closure.paths.len() <= MAX_PATHS);
    Ok(())
}

fn validate_graph(graph: &Graph, observed: &Graph, role: &str) -> Result<(), Issue> {
    if graph.role != role || observed.role != role {
        return Err(Issue::MissingGraph);
    }
    if graph != observed {
        return Err(Issue::GraphMismatch);
    }
    if !super::is_content_ref(&graph.graph_ref) {
        return Err(Issue::InvalidIdentity);
    }
    if graph.paths.is_empty() || graph.paths.len() > MAX_PATHS {
        return Err(Issue::IncompletePaths);
    }
    if graph.paths.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Issue::InvalidPath);
    }
    if !graph.paths.iter().all(|path| is_store_root(path)) {
        return Err(Issue::InvalidPath);
    }
    debug_assert_eq!(graph.role, role);
    debug_assert!(!graph.paths.is_empty() && graph.paths.len() <= MAX_PATHS);
    Ok(())
}

/// The signed output's actual Nix closure must be exactly the measured listing plus the output.
///
/// Nix records every store path whose hash occurs in the output's bytes, so a binary that loads an
/// unlisted path, or an output that names its attestation or any derivation, leaves an unlisted
/// reference here.
// r[impl molten.startup_binding.runtime_closure]
pub fn validate_output_closure(closure: &Closure, output: &str, actual: &[alloc::string::String]) -> Result<(), Issue> {
    if !is_store_root(output) {
        return Err(Issue::InvalidPath);
    }
    let mut referenced = alloc::collections::BTreeSet::new();
    let mut has_output = false;
    for path in actual {
        if !is_store_root(path) {
            return Err(Issue::InvalidPath);
        }
        if path == output {
            has_output = true;
        } else {
            referenced.insert(path.as_str());
        }
    }
    if !has_output {
        return Err(Issue::InvalidPath);
    }
    if referenced.iter().any(|path| path.ends_with(".drv")) {
        return Err(Issue::DerivationPath);
    }
    let listed = closure
        .paths
        .iter()
        .map(|measured| measured.path.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    if referenced != listed {
        return Err(Issue::UnlistedReference);
    }
    debug_assert!(has_output);
    debug_assert_eq!(referenced.len(), listed.len());
    Ok(())
}

pub fn is_store_root(path: &str) -> bool {
    crate::store_path::is_canonical_store_root_entry(path)
}

#[cfg(test)]
mod tests;

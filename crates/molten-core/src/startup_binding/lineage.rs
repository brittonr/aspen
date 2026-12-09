//! Measured closures, each declared by the producer profile that carries it.
//!
//! The runtime binding carries only the candidate's runtime closure. The build attestation carries
//! all six build, compiler and runtime cohorts, including the distinct Octet compiler.

/// Measured union of all six graphs; real candidate plus vendored gate closures exceed 16k roots.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub const MAX_PATHS: usize = 65_536;
/// Raw graph file bound (one store root per line).
pub const MAX_GRAPH_BYTES: u64 = 67_108_864;
/// Measured closure JSON bound: six role inventories plus the measured union.
pub const MAX_CLOSURE_BYTES: u64 = 134_217_728;
/// Upper bound for one store root rendered in path-info JSON references.
pub const MAX_PATH_JSON_BYTES: usize = 320;
/// Build attestation roles: the full build provenance, verified off-node.
pub const ROLES: [&str; 6] = [
    "candidate-build",
    "candidate-compiler",
    "candidate-runtime",
    "gate-build",
    "gate-compiler",
    "gate-runtime",
];
/// Runtime binding roles: what the shipped binaries load, verified by every node.
pub const RUNTIME_ROLES: [&str; 1] = ["candidate-runtime"];

/// One measured closure kind: its retained file, schema, graph roles, and whether it may name
/// derivations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Profile {
    pub file: &'static str,
    pub schema: &'static str,
    pub roles: &'static [&'static str],
    pub admits_derivations: bool,
}

/// The attestation's full build closure; it legitimately lists the candidate and gate `.drv` files.
pub const BUILD: Profile = Profile {
    file: "build-closure",
    schema: "molten-measured-build-closure-v1",
    roles: &ROLES,
    admits_derivations: true,
};

/// The runtime binding's closure: the candidate runtime cohort only, never a derivation.
// r[impl molten.startup_binding.runtime_closure]
pub const RUNTIME: Profile = Profile {
    file: "runtime-closure",
    schema: "molten-measured-runtime-closure-v1",
    roles: &RUNTIME_ROLES,
    admits_derivations: false,
};

/// The closure a node measures for `producer_profile`, or `None` for an unadmitted producer.
pub fn declared(producer_profile: &str) -> Option<&'static Profile> {
    (producer_profile == super::PRODUCER_PROFILE).then_some(&RUNTIME)
}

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
    Ok(())
}

pub fn is_store_root(path: &str) -> bool {
    let Some(leaf) = path.strip_prefix("/nix/store/") else {
        return false;
    };
    !leaf.is_empty()
        && leaf.len() <= 256
        && leaf != "."
        && leaf != ".."
        && !leaf.bytes().any(|byte| byte == b'/' || byte.is_ascii_whitespace() || byte.is_ascii_control())
}

#[cfg(test)]
mod tests;

/// Measured union of all six graphs; real candidate plus vendored gate closures exceed 16k roots.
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
    (producer_profile == super::super::PRODUCER_PROFILE).then_some(&RUNTIME)
}

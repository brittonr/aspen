//! The operator's environment declaration (`environment.json`, exported from
//! `config/consensus-production-admission/environments/<environment>.ncl`). Its ref is the
//! `blake3:` of its canonical JSON (sorted keys, no whitespace), the policy's `failure_model_ref`.
//! It is also the independent key source production evidence is authenticated against: each
//! member's readiness probe key and the campaign controller's client key.

pub const DECLARATION_SCHEMA: &str = "molten.consensus.environment-declaration.v1";

/// The fields the shell checks; the ref covers the whole document.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct EnvironmentDeclaration {
    pub schema: String,
    pub environment: String,
    pub algorithm_profile: String,
    pub profile_version: String,
    pub implementation_id: String,
    pub voters: usize,
    pub hosts: Vec<DeclaredHost>,
    pub topology: DeclaredTopology,
    #[serde(skip)]
    pub declaration_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DeclaredHost {
    pub member: String,
    pub node_id: String,
    pub address: std::net::Ipv4Addr,
    pub peer_port: u16,
    pub client_port: u16,
    pub public_port: u16,
    /// The member's readiness probe public key, which signs its readiness proofs.
    pub probe_public_key: String,
}

impl DeclaredHost {
    /// The member's public endpoint, `<address>:<public_port>`.
    pub fn endpoint(&self) -> String {
        std::net::SocketAddr::from((self.address, self.public_port)).to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DeclaredTopology {
    /// The campaign controller's client public key, which signs every campaign request.
    pub controller_client_public_key: String,
}

/// The cohort one node is about to serve in, from its signed service configuration.
pub struct CohortMembership<'a> {
    pub node_id: &'a str,
    pub voters: &'a [String],
    /// Each voter's public endpoint.
    pub public_endpoints: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
    pub peer_bind: std::net::SocketAddr,
    pub client_bind: std::net::SocketAddr,
}

/// Parse a declaration and compute its canonical ref.
pub fn parse_declaration(document: &serde_json::Value) -> crate::failures::Result<EnvironmentDeclaration> {
    let canonical = canonical_json(document)?;
    let bytes = serde_json::to_vec(&canonical).map_err(|error| denied(&error.to_string()))?;
    let mut declaration: EnvironmentDeclaration =
        serde_json::from_value(canonical).map_err(|error| denied(&error.to_string()))?;
    declaration.declaration_ref = crate::codec::content_ref_from_bytes(&bytes);
    let is_live_engine = declaration.algorithm_profile == super::super::LIVE_RAFT_ALGORITHM_PROFILE
        && declaration.implementation_id == super::super::LIVE_RAFT_IMPLEMENTATION_PROFILE;
    let node_ids = declaration
        .hosts
        .iter()
        .map(|host| host.node_id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let is_profile_valid = declaration.schema == DECLARATION_SCHEMA && is_live_engine;
    let is_cohort_sized = declaration.hosts.len() == declaration.voters && node_ids.len() == declaration.voters;
    if !is_profile_valid || !is_cohort_sized {
        return Err(denied("environment declaration is not a static live Raft cohort"));
    }
    if !has_distinct_keys(&declaration) {
        return Err(denied("environment declaration keys are malformed, shared, or the client's is a member's"));
    }
    debug_assert_eq!(declaration.hosts.len(), declaration.voters);
    debug_assert!(!declaration.declaration_ref.is_empty());
    Ok(declaration)
}

/// Every declared key is a canonical Ed25519 public key; the members' probe keys are distinct, and
/// none is the controller's client key.
// r[impl molten.fabric_consistency.production_evidence_keys]
fn has_distinct_keys(declaration: &EnvironmentDeclaration) -> bool {
    let client = declaration.topology.controller_client_public_key.as_str();
    let probes = declaration
        .hosts
        .iter()
        .map(|host| host.probe_public_key.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let is_key = |key: &str| key.parse::<iroh::PublicKey>().is_ok_and(|parsed| parsed.to_string() == key);
    let has_member_keys = probes.len() == declaration.hosts.len() && probes.iter().all(|key| is_key(key));
    is_key(client) && has_member_keys && !probes.contains(client)
}

/// One step of the canonical rebuild: visit a value, or assemble an array or object from the
/// last rebuilt children.
#[octet::sealed_enum]
enum Step<'a> {
    Visit(&'a serde_json::Value),
    Array(usize),
    Object(Vec<String>),
}

/// Sorted-key JSON with integer numbers only, so the shell and `jq -cS` agree byte for byte. An
/// explicit work stack replaces recursion; the declaration's size bounds both stacks.
fn canonical_json(value: &serde_json::Value) -> crate::failures::Result<serde_json::Value> {
    let mut steps = vec![Step::Visit(value)];
    let mut built: Vec<serde_json::Value> = Vec::new();
    while let Some(step) = steps.pop() {
        let rebuilt = match step {
            Step::Visit(serde_json::Value::Number(number)) if number.is_f64() => {
                return Err(denied("environment declaration numbers must be integers"));
            }
            Step::Visit(serde_json::Value::Array(items)) => {
                steps.push(Step::Array(items.len()));
                steps.extend(items.iter().rev().map(Step::Visit));
                continue;
            }
            Step::Visit(serde_json::Value::Object(fields)) => {
                let sorted = fields.iter().collect::<std::collections::BTreeMap<_, _>>();
                steps.push(Step::Object(sorted.keys().map(|key| (*key).clone()).collect()));
                steps.extend(sorted.values().rev().map(|field| Step::Visit(field)));
                continue;
            }
            Step::Visit(scalar) => scalar.clone(),
            Step::Array(len) => serde_json::Value::Array(built.split_off(built.len().saturating_sub(len))),
            Step::Object(keys) => {
                let values = built.split_off(built.len().saturating_sub(keys.len()));
                serde_json::Value::Object(keys.into_iter().zip(values).collect())
            }
        };
        if built.len() >= MAX_DECLARATION_VALUES {
            return Err(denied("environment declaration exceeds its value bound"));
        }
        built.push(rebuilt);
    }
    debug_assert!(steps.is_empty());
    debug_assert!(built.len() <= MAX_DECLARATION_VALUES);
    built.pop().ok_or_else(|| denied("environment declaration is empty"))
}

/// The most JSON values a declaration may hold at once while it is rebuilt.
const MAX_DECLARATION_VALUES: usize = 65_536;

impl EnvironmentDeclaration {
    /// The node, its binds, and the whole cohort must be exactly the declared hosts.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub fn admit_membership(&self, cohort: &CohortMembership<'_>) -> crate::failures::Result<()> {
        let declared = self.hosts.iter().map(|host| host.node_id.as_str()).collect::<std::collections::BTreeSet<_>>();
        let voters = cohort.voters.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>();
        let endpoints = cohort.public_endpoints.keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>();
        if voters != declared || endpoints != declared || cohort.voters.len() != self.voters {
            return Err(denied("cohort voters are not exactly the declared hosts"));
        }
        let is_declared_endpoint = |host: &DeclaredHost| {
            cohort.public_endpoints.get(&host.node_id)
                == Some(&std::net::SocketAddr::from((host.address, host.public_port)))
        };
        if !self.hosts.iter().all(is_declared_endpoint) {
            return Err(denied("a cohort public endpoint is not its declared address and port"));
        }
        let local = self
            .hosts
            .iter()
            .find(|host| host.node_id == cohort.node_id)
            .ok_or_else(|| denied("this node is not a declared host"))?;
        if cohort.peer_bind != std::net::SocketAddr::from((local.address, local.peer_port))
            || cohort.client_bind != std::net::SocketAddr::from((local.address, local.client_port))
        {
            return Err(denied("this node's binds are not its declared address and ports"));
        }
        debug_assert_eq!(cohort.voters.len(), self.voters);
        debug_assert_eq!(local.node_id, cohort.node_id);
        Ok(())
    }
}

fn denied(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("production environment declaration denied: {message}"))
}

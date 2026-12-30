//! Typed parser and invariant verifier for `dynamic-environment-declaration.v1` JSON exported from
//! `config/consensus-production-admission/environments/{onix-home-lan-4vm-dynamic-v1,
//! onix-local-nixos-vm-dynamic-v1}.ncl`.

const MAX_DECLARATION_VALUES: usize = 65_536;

/// Execution rail declared by `dynamic-environment-declaration.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionRail {
    MultiHostLan,
    HermeticNixosVm,
}

impl ExecutionRail {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MultiHostLan => "multi-host-lan",
            Self::HermeticNixosVm => "hermetic-nixos-vm",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DynamicEnvironmentDeclaration {
    pub schema: String,
    pub environment: String,
    pub algorithm_profile: String,
    pub profile_version: String,
    pub implementation_id: String,
    pub execution_rail: ExecutionRail,
    pub membership: DynamicMembership,
    pub hosts: Vec<DynamicMember>,
    pub topology: DynamicTopology,
    pub placement_readback: PlacementReadbackPolicy,
    pub capability_scope: CapabilityScope,
    pub evidence_classes: Vec<String>,
    pub admissible_run_kinds: Vec<String>,
    #[serde(skip)]
    pub declaration_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DynamicMembership {
    pub mode: String,
    pub initial_voters: usize,
    pub min_voters: usize,
    pub max_voters: usize,
    pub reconfiguration_sequence: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DynamicMember {
    pub member: String,
    pub node_id: String,
    pub initial_role: String,
    pub fault_domain: String,
    pub address: std::net::Ipv4Addr,
    pub vm_subnet: String,
    pub hypervisor: String,
    pub physical_host: String,
    pub physical_address: std::net::Ipv4Addr,
    pub physical_interface: String,
    pub peer_port: u16,
    pub client_port: u16,
    pub public_port: u16,
    pub probe_public_key: String,
}

impl DynamicMember {
    pub fn endpoint(&self) -> String {
        std::net::SocketAddr::from((self.address, self.public_port)).to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct DynamicTopology {
    pub segment: String,
    pub nat: String,
    pub membership: String,
    pub controller: String,
    pub controller_client_public_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct PlacementReadbackPolicy {
    pub distinct_physical_hosts_required: bool,
    pub required: bool,
    pub independent_of_guest_endpoint_signature: bool,
    pub mode: String,
    pub verifier_sources: Vec<String>,
    pub reject_guest_signature_only: bool,
    pub reject_same_physical_host_endpoints: bool,
    pub reject_loopback_paths: bool,
    pub reject_simulated_network_backends: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CapabilityScope {
    pub cross_host_admissible: bool,
    pub allowed_families: Vec<String>,
    pub forbidden_families: Vec<String>,
    pub unexecuted_row_status: String,
}

/// Parses a `dynamic-environment-declaration.v1` JSON value, computes its canonical BLAKE3 ref,
/// and enforces all rail, key, membership, placement, and capability-scope invariants fail-closed.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn parse_dynamic_declaration(
    document: &serde_json::Value,
) -> Result<DynamicEnvironmentDeclaration, super::bundle::DynamicIssue> {
    if document.get("schema").and_then(serde_json::Value::as_str)
        == Some(crate::fabric_consistency::raft::source::DECLARATION_SCHEMA)
    {
        return Err(super::bundle::DynamicIssue::StaticDeclarationRejected);
    }
    if document
        .get("profile_version")
        .and_then(serde_json::Value::as_str)
        .is_some_and(super::classes::is_forbidden_static_profile)
    {
        return Err(super::bundle::DynamicIssue::StaticDeclarationRejected);
    }
    let canonical = canonical_json(document)?;
    let bytes = serde_json::to_vec(&canonical).map_err(|_| super::bundle::DynamicIssue::Declaration)?;
    let mut decl: DynamicEnvironmentDeclaration =
        serde_json::from_value(canonical).map_err(|_| super::bundle::DynamicIssue::Declaration)?;
    decl.declaration_ref = crate::codec::content_ref_from_bytes(&bytes);
    validate_dynamic_declaration(&decl)?;
    Ok(decl)
}

fn validate_dynamic_declaration(decl: &DynamicEnvironmentDeclaration) -> Result<(), super::bundle::DynamicIssue> {
    if decl.schema != super::classes::DYNAMIC_DECLARATION_SCHEMA
        || decl.algorithm_profile != super::classes::DYNAMIC_ALGORITHM_PROFILE
        || decl.profile_version != super::classes::DYNAMIC_PROFILE_VERSION
        || decl.implementation_id != super::classes::DYNAMIC_IMPLEMENTATION_ID
        || decl.environment.is_empty()
    {
        return Err(super::bundle::DynamicIssue::Declaration);
    }
    validate_membership(decl)?;
    validate_keys_and_addresses(decl)?;
    validate_classes_and_kinds(decl)?;
    validate_rail_invariants(decl)?;
    Ok(())
}

fn validate_membership(decl: &DynamicEnvironmentDeclaration) -> Result<(), super::bundle::DynamicIssue> {
    let m = &decl.membership;
    let initial_count = decl.hosts.iter().filter(|host| host.initial_role == "voter").count();
    let is_seq_valid = m.reconfiguration_sequence.len() >= 3
        && m.reconfiguration_sequence.first() == Some(&m.initial_voters)
        && m.reconfiguration_sequence.contains(&m.max_voters)
        && m.reconfiguration_sequence.iter().all(|&count| count >= m.min_voters && count <= m.max_voters)
        && m.reconfiguration_sequence.windows(2).all(|pair| pair[0].abs_diff(pair[1]) == 1);
    if m.mode != "dynamic-single-server-v1"
        || m.min_voters < 3
        || m.initial_voters < m.min_voters
        || m.max_voters <= m.initial_voters
        || decl.hosts.len() != m.max_voters
        || initial_count != m.initial_voters
        || !is_seq_valid
    {
        return Err(super::bundle::DynamicIssue::Declaration);
    }
    Ok(())
}

fn validate_keys_and_addresses(decl: &DynamicEnvironmentDeclaration) -> Result<(), super::bundle::DynamicIssue> {
    let is_key = |key: &str| key.parse::<iroh::PublicKey>().is_ok_and(|parsed| parsed.to_string() == key);
    let client = decl.topology.controller_client_public_key.as_str();
    if !is_key(client) {
        return Err(super::bundle::DynamicIssue::Declaration);
    }
    let mut members = std::collections::BTreeSet::new();
    let mut node_ids = std::collections::BTreeSet::new();
    let mut domains = std::collections::BTreeSet::new();
    let mut addrs = std::collections::BTreeSet::new();
    let mut probes = std::collections::BTreeSet::new();
    for host in &decl.hosts {
        if host.address.is_loopback()
            || host.address.is_unspecified()
            || host.physical_address.is_loopback()
            || host.physical_address.is_unspecified()
        {
            return Err(super::bundle::DynamicIssue::LoopbackPathDenied);
        }
        if !is_key(&host.probe_public_key) || host.probe_public_key == client {
            return Err(super::bundle::DynamicIssue::Declaration);
        }
        let is_unique = members.insert(host.member.as_str())
            && node_ids.insert(host.node_id.as_str())
            && domains.insert(host.fault_domain.as_str())
            && addrs.insert(host.address)
            && probes.insert(host.probe_public_key.as_str());
        if !is_unique {
            return Err(super::bundle::DynamicIssue::Declaration);
        }
    }
    Ok(())
}

fn validate_classes_and_kinds(decl: &DynamicEnvironmentDeclaration) -> Result<(), super::bundle::DynamicIssue> {
    let has_matching_classes = decl.evidence_classes.len() == super::classes::DYNAMIC_EVIDENCE_CLASSES.len()
        && decl.evidence_classes.iter().zip(super::classes::DYNAMIC_EVIDENCE_CLASSES).all(|(a, b)| a == b);
    let has_matching_kinds = decl.admissible_run_kinds.len() == super::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS.len()
        && decl
            .admissible_run_kinds
            .iter()
            .zip(super::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS)
            .all(|(a, b)| a == b);
    let is_rejecting_simulated = super::classes::REQUIRED_REJECTED_SIMULATED_BACKENDS
        .iter()
        .all(|backend| decl.placement_readback.reject_simulated_network_backends.iter().any(|b| b == backend));
    if !has_matching_classes
        || !has_matching_kinds
        || !decl.placement_readback.reject_loopback_paths
        || !is_rejecting_simulated
        || decl.capability_scope.unexecuted_row_status != "not-recorded"
    {
        return Err(super::bundle::DynamicIssue::Declaration);
    }
    Ok(())
}

fn validate_rail_invariants(decl: &DynamicEnvironmentDeclaration) -> Result<(), super::bundle::DynamicIssue> {
    let pr = &decl.placement_readback;
    let scope = &decl.capability_scope;
    let allowed: std::collections::BTreeSet<&str> = scope.allowed_families.iter().map(String::as_str).collect();
    let forbidden: std::collections::BTreeSet<&str> = scope.forbidden_families.iter().map(String::as_str).collect();
    if allowed.is_empty() || !allowed.is_disjoint(&forbidden) {
        return Err(super::bundle::DynamicIssue::Declaration);
    }
    match decl.execution_rail {
        ExecutionRail::MultiHostLan => {
            let phys_hosts: std::collections::BTreeSet<&str> =
                decl.hosts.iter().map(|h| h.physical_host.as_str()).collect();
            let phys_addrs: std::collections::BTreeSet<std::net::Ipv4Addr> =
                decl.hosts.iter().map(|h| h.physical_address).collect();
            let is_allowed_valid = allowed.iter().all(|family| super::classes::CROSS_HOST_FAMILIES.contains(family));
            let is_forbidden_valid = super::classes::NIXOS_VM_FAMILIES.iter().all(|family| forbidden.contains(family));
            if phys_hosts.len() != decl.hosts.len()
                || phys_addrs.len() != decl.hosts.len()
                || !pr.required
                || !pr.distinct_physical_hosts_required
                || !pr.independent_of_guest_endpoint_signature
                || pr.mode != super::classes::PLACEMENT_MODE_HOST_LAYER
                || !pr.reject_guest_signature_only
                || !pr.reject_same_physical_host_endpoints
                || !scope.cross_host_admissible
                || !is_allowed_valid
                || !is_forbidden_valid
            {
                return Err(super::bundle::DynamicIssue::Declaration);
            }
        }
        ExecutionRail::HermeticNixosVm => {
            let is_allowed_valid = allowed.iter().all(|family| super::classes::NIXOS_VM_FAMILIES.contains(family));
            let is_forbidden_valid =
                super::classes::CROSS_HOST_FAMILIES.iter().all(|family| forbidden.contains(family));
            if pr.required
                || pr.distinct_physical_hosts_required
                || pr.independent_of_guest_endpoint_signature
                || pr.mode != super::classes::PLACEMENT_MODE_NIXOS_VM_LOCAL
                || scope.cross_host_admissible
                || !is_allowed_valid
                || !is_forbidden_valid
            {
                return Err(super::bundle::DynamicIssue::Declaration);
            }
        }
    }
    Ok(())
}

enum Step<'a> {
    Visit(&'a serde_json::Value),
    Array(usize),
    Object(Vec<String>),
}

fn canonical_json(value: &serde_json::Value) -> Result<serde_json::Value, super::bundle::DynamicIssue> {
    let mut steps = vec![Step::Visit(value)];
    let mut built: Vec<serde_json::Value> = Vec::new();
    while let Some(step) = steps.pop() {
        let rebuilt = match step {
            Step::Visit(serde_json::Value::Number(number)) if number.is_f64() => {
                return Err(super::bundle::DynamicIssue::Declaration);
            }
            Step::Visit(serde_json::Value::Array(items)) => {
                steps.push(Step::Array(items.len()));
                steps.extend(items.iter().rev().map(Step::Visit));
                continue;
            }
            Step::Visit(serde_json::Value::Object(fields)) => {
                let sorted: std::collections::BTreeMap<_, _> = fields.iter().collect();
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
            return Err(super::bundle::DynamicIssue::Declaration);
        }
        built.push(rebuilt);
    }
    built.pop().ok_or(super::bundle::DynamicIssue::Declaration)
}

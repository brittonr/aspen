//! Typed parser and invariant verifier for `dynamic-environment-declaration.v1` JSON exported from
//! `config/consensus-production-admission/environments/{onix-home-lan-4vm-dynamic-v1,
//! onix-local-nixos-vm-dynamic-v1}.ncl`.

mod checks;

/// Execution rail declared by `dynamic-environment-declaration.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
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
    let canonical = self::checks::canonical_json(document)?;
    let bytes = serde_json::to_vec(&canonical).map_err(|_| super::bundle::DynamicIssue::Declaration)?;
    let mut decl: DynamicEnvironmentDeclaration =
        serde_json::from_value(canonical).map_err(|_| super::bundle::DynamicIssue::Declaration)?;
    decl.declaration_ref = crate::codec::content_ref_from_bytes(&bytes);
    self::checks::validate_dynamic_declaration(&decl)?;
    debug_assert!(!decl.declaration_ref.is_empty());
    debug_assert!(!bytes.is_empty());
    Ok(decl)
}

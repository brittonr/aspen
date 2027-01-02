//! Independent host-layer physical placement readback, mandatory `single-member-disk-loss`
//! rebuild proofs, and `3 -> 4 -> 3` single-server reconfiguration proofs.

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostPlacementRecord {
    pub node_id: String,
    pub endpoint: String,
    pub physical_host: String,
    pub physical_address: std::net::Ipv4Addr,
    pub host_machine_id_digest: String,
    pub hypervisor_unit: String,
    pub route_next_hop: std::net::Ipv4Addr,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalPlacementReadback {
    pub schema: String,
    pub mode: String,
    pub verifier_sources: Vec<String>,
    pub placements: Vec<HostPlacementRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskLossRebuildProof {
    pub wiped_member: String,
    pub wiped_raft_store_empty: bool,
    pub preserved_identity_and_keys: bool,
    pub fence_term: u64,
    pub max_reported_term: u64,
    pub caught_up_commit_term: u64,
    pub trigger_mechanism: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReconfigurationProof {
    pub observed_sequence: Vec<usize>,
    pub added_voter: String,
    pub removed_voter: String,
    pub single_server_step_only: bool,
    pub zero_safety_violations: bool,
    pub committed_writes_linearizable: u64,
}

/// Validates independent host-layer physical placement readback for `multi-host-lan` /
/// `*-cross-host`.
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn verify_physical_placement(
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    readback: &PhysicalPlacementReadback,
) -> Result<(), super::super::issue::DynamicIssue> {
    if readback.mode == "guest-endpoint-signature-only" {
        return Err(super::super::issue::DynamicIssue::PlacementGuestSigOnly);
    }
    if readback.schema != super::super::classes::PLACEMENT_READBACK_SCHEMA
        || readback.mode != super::super::classes::PLACEMENT_MODE_HOST_LAYER
        || readback.verifier_sources.is_empty()
    {
        return Err(super::super::issue::DynamicIssue::PlacementReadbackMissing);
    }
    let has_declared_source = readback
        .verifier_sources
        .iter()
        .all(|src| declaration.placement_readback.verifier_sources.contains(src));
    if !has_declared_source || readback.placements.len() != declaration.hosts.len() {
        return Err(super::super::issue::DynamicIssue::PlacementReadbackMissing);
    }
    let mut phys_hosts = std::collections::BTreeSet::new();
    let mut phys_addrs = std::collections::BTreeSet::new();
    let mut machine_ids = std::collections::BTreeSet::new();
    let mut seen_nodes = std::collections::BTreeSet::new();
    for record in &readback.placements {
        let is_bad_phys_addr = record.physical_address.is_loopback() || record.physical_address.is_unspecified();
        let is_bad_next_hop = record.route_next_hop.is_loopback() || record.route_next_hop.is_unspecified();
        if is_loopback_endpoint(&record.endpoint) || is_bad_phys_addr || is_bad_next_hop {
            return Err(super::super::issue::DynamicIssue::LoopbackPathDenied);
        }
        let is_distinct = phys_hosts.insert(record.physical_host.as_str())
            && phys_addrs.insert(record.physical_address)
            && machine_ids.insert(record.host_machine_id_digest.as_str());
        if !is_distinct {
            return Err(super::super::issue::DynamicIssue::PlacementSamePhysicalHost);
        }
        let Some(declared) = declaration.hosts.iter().find(|h| h.node_id == record.node_id) else {
            return Err(super::super::issue::DynamicIssue::Cohort);
        };
        let is_declared_match = record.endpoint == declared.endpoint()
            && record.physical_host == declared.physical_host
            && record.physical_address == declared.physical_address;
        let has_host_metadata = crate::live_reliability::profile::is_ref(&record.host_machine_id_digest)
            && !record.hypervisor_unit.trim().is_empty();
        if !seen_nodes.insert(record.node_id.as_str()) || !is_declared_match || !has_host_metadata {
            return Err(super::super::issue::DynamicIssue::PlacementReadbackMissing);
        }
    }
    debug_assert_eq!(seen_nodes.len(), declaration.hosts.len());
    debug_assert_eq!(phys_hosts.len(), declaration.hosts.len());
    Ok(())
}

pub fn verify_disk_loss_proof(
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    proof: &DiskLossRebuildProof,
) -> Result<(), super::super::issue::DynamicIssue> {
    if proof.trigger_mechanism == "vm-reboot" || proof.trigger_mechanism == "reboot" {
        return Err(super::super::issue::DynamicIssue::RebootSubstitutedForDiskLoss);
    }
    let has_member = declaration.hosts.iter().any(|h| h.member == proof.wiped_member);
    let has_valid_wipe =
        proof.trigger_mechanism == "single-member-disk-loss" && has_member && proof.wiped_raft_store_empty;
    let has_valid_terms = proof.preserved_identity_and_keys
        && proof.fence_term > proof.max_reported_term
        && proof.caught_up_commit_term >= proof.fence_term;
    if !has_valid_wipe || !has_valid_terms {
        return Err(super::super::issue::DynamicIssue::DiskLossRequired);
    }
    Ok(())
}

pub fn verify_reconfiguration_proof(
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    proof: &ReconfigurationProof,
) -> Result<(), super::super::issue::DynamicIssue> {
    let has_added_voter = declaration.hosts.iter().any(|h| h.member == proof.added_voter);
    let has_removed_voter = declaration.hosts.iter().any(|h| h.member == proof.removed_voter);
    let has_valid_membership = proof.observed_sequence == declaration.membership.reconfiguration_sequence
        && has_added_voter
        && has_removed_voter;
    let has_valid_safety =
        proof.single_server_step_only && proof.zero_safety_violations && proof.committed_writes_linearizable > 0;
    if !has_valid_membership || !has_valid_safety {
        return Err(super::super::issue::DynamicIssue::ReconfigurationProofInvalid);
    }
    Ok(())
}

pub fn is_loopback_endpoint(endpoint: &str) -> bool {
    if endpoint.starts_with("localhost:") || endpoint.starts_with("[::1]:") || endpoint.starts_with("127.") {
        return true;
    }
    endpoint
        .parse::<std::net::SocketAddr>()
        .is_ok_and(|addr| addr.ip().is_loopback() || addr.ip().is_unspecified())
}

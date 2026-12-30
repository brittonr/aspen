//! Independent host-layer physical placement readback, mandatory `single-member-disk-loss`
//! rebuild proofs, and `3 -> 4 -> 3` single-server reconfiguration proofs.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::net::SocketAddr;

use super::classes::PLACEMENT_MODE_HOST_LAYER;
use super::classes::PLACEMENT_READBACK_SCHEMA;
use super::declaration::DynamicEnvironmentDeclaration;
use super::issue::DynamicIssue;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostPlacementRecord {
    pub node_id: String,
    pub endpoint: String,
    pub physical_host: String,
    pub physical_address: Ipv4Addr,
    pub host_machine_id_digest: String,
    pub hypervisor_unit: String,
    pub route_next_hop: Ipv4Addr,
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
    declaration: &DynamicEnvironmentDeclaration,
    readback: &PhysicalPlacementReadback,
) -> Result<(), DynamicIssue> {
    if readback.mode == "guest-endpoint-signature-only" {
        return Err(DynamicIssue::PlacementGuestSigOnly);
    }
    if readback.schema != PLACEMENT_READBACK_SCHEMA
        || readback.mode != PLACEMENT_MODE_HOST_LAYER
        || readback.verifier_sources.is_empty()
    {
        return Err(DynamicIssue::PlacementReadbackMissing);
    }
    let has_declared_source = readback
        .verifier_sources
        .iter()
        .all(|src| declaration.placement_readback.verifier_sources.contains(src));
    if !has_declared_source || readback.placements.len() != declaration.hosts.len() {
        return Err(DynamicIssue::PlacementReadbackMissing);
    }
    let mut phys_hosts = BTreeSet::new();
    let mut phys_addrs = BTreeSet::new();
    let mut machine_ids = BTreeSet::new();
    let mut seen_nodes = BTreeSet::new();
    for record in &readback.placements {
        if is_loopback_endpoint(&record.endpoint)
            || record.physical_address.is_loopback()
            || record.physical_address.is_unspecified()
            || record.route_next_hop.is_loopback()
            || record.route_next_hop.is_unspecified()
        {
            return Err(DynamicIssue::LoopbackPathDenied);
        }
        let is_distinct = phys_hosts.insert(record.physical_host.as_str())
            && phys_addrs.insert(record.physical_address)
            && machine_ids.insert(record.host_machine_id_digest.as_str());
        if !is_distinct {
            return Err(DynamicIssue::PlacementSamePhysicalHost);
        }
        let Some(declared) = declaration.hosts.iter().find(|h| h.node_id == record.node_id) else {
            return Err(DynamicIssue::Cohort);
        };
        if !seen_nodes.insert(record.node_id.as_str())
            || record.endpoint != declared.endpoint()
            || record.physical_host != declared.physical_host
            || record.physical_address != declared.physical_address
            || !crate::live_reliability::profile::is_ref(&record.host_machine_id_digest)
            || record.hypervisor_unit.trim().is_empty()
        {
            return Err(DynamicIssue::PlacementReadbackMissing);
        }
    }
    Ok(())
}

pub fn verify_disk_loss_proof(
    declaration: &DynamicEnvironmentDeclaration,
    proof: &DiskLossRebuildProof,
) -> Result<(), DynamicIssue> {
    if proof.trigger_mechanism == "vm-reboot" || proof.trigger_mechanism == "reboot" {
        return Err(DynamicIssue::RebootSubstitutedForDiskLoss);
    }
    let has_member = declaration.hosts.iter().any(|h| h.member == proof.wiped_member);
    if proof.trigger_mechanism != "single-member-disk-loss"
        || !has_member
        || !proof.wiped_raft_store_empty
        || !proof.preserved_identity_and_keys
        || proof.fence_term <= proof.max_reported_term
        || proof.caught_up_commit_term < proof.fence_term
    {
        return Err(DynamicIssue::DiskLossRequired);
    }
    Ok(())
}

pub fn verify_reconfiguration_proof(
    declaration: &DynamicEnvironmentDeclaration,
    proof: &ReconfigurationProof,
) -> Result<(), DynamicIssue> {
    let has_added_voter = declaration.hosts.iter().any(|h| h.member == proof.added_voter);
    let has_removed_voter = declaration.hosts.iter().any(|h| h.member == proof.removed_voter);
    if proof.observed_sequence != declaration.membership.reconfiguration_sequence
        || !has_added_voter
        || !has_removed_voter
        || !proof.single_server_step_only
        || !proof.zero_safety_violations
        || proof.committed_writes_linearizable == 0
    {
        return Err(DynamicIssue::ReconfigurationProofInvalid);
    }
    Ok(())
}

pub fn is_loopback_endpoint(endpoint: &str) -> bool {
    if endpoint.starts_with("localhost:") || endpoint.starts_with("[::1]:") || endpoint.starts_with("127.") {
        return true;
    }
    endpoint
        .parse::<SocketAddr>()
        .is_ok_and(|addr| addr.ip().is_loopback() || addr.ip().is_unspecified())
}

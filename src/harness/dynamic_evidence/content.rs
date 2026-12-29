//! Bounded <=128 MiB per-run content re-read and independent content judges for
//! `live-raft-dynamic-v1` runs: verifies `summary.json`, `selection.json` / `selection_ref`,
//! declaration-keyed readiness probes and controller invocations, physical placement readback,
//! `3 -> 4 -> 3` reconfiguration proof, and mandatory `single-member-disk-loss` proof.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::bundle::DynamicInput;
use super::bundle::DynamicReader;
use super::bundle::DynamicRun;
use super::classes::DYNAMIC_PROFILE_VERSION;
use super::classes::DYNAMIC_SELECTION_SCHEMA;
use super::classes::DYNAMIC_SUMMARY_SCHEMA;
use super::classes::DynamicRunKind;
use super::classes::admissible_dynamic_run_kinds;
use super::classes::is_forbidden_static_profile;
use super::classes::is_rejected_simulated_backend;
pub use super::content_model::*;
use super::declaration::DynamicEnvironmentDeclaration;
use super::declaration::ExecutionRail;
use super::issue::DynamicIssue;
pub use super::placement::*;
use crate::live_reliability::authority::Challenge;
use crate::live_reliability::campaign::bundle::Artifact;

/// On-demand bounded artifact reader for one dynamic run, verifying exact BLAKE3 digests on every
/// re-read and enforcing the `<=128 MiB` per-run judged byte budget.
pub struct ListedArtifacts<'a, 'r> {
    run_id: &'a str,
    listed: BTreeMap<&'a str, &'a str>,
    read: &'a mut DynamicReader<'r>,
    remaining: u64,
}

impl<'a, 'r> ListedArtifacts<'a, 'r> {
    pub fn of(run: &'a DynamicRun<Artifact>, read: &'a mut DynamicReader<'r>, judged_bytes: u64) -> Self {
        let listed = run
            .artifacts
            .iter()
            .filter_map(|artifact| {
                let inside = artifact.path.strip_prefix(run.run_id.as_str())?.strip_prefix('/')?;
                Some((inside, artifact.blake3.as_str()))
            })
            .collect();
        Self {
            run_id: &run.run_id,
            listed,
            read,
            remaining: judged_bytes,
        }
    }

    pub fn run_id(&self) -> &'a str {
        self.run_id
    }

    pub fn file(&mut self, name: &str) -> Result<Option<Vec<u8>>, DynamicIssue> {
        let Some(&expected_digest) = self.listed.get(name) else {
            return Ok(None);
        };
        let bytes = (self.read)(&format!("{}/{name}", self.run_id))?;
        if crate::live_reliability::campaign::digest(&bytes) != expected_digest {
            return Err(DynamicIssue::Digest);
        }
        self.remaining = self.remaining.checked_sub(bytes.len() as u64).ok_or(DynamicIssue::JudgedBytes)?;
        Ok(Some(bytes))
    }
}

#[derive(serde::Deserialize)]
struct SchemaProbe {
    schema: Option<String>,
}

/// Validates any retained dynamic campaign summary encountered during digesting.
pub fn check_summary_bytes(input: &DynamicInput, run_id: &str, bytes: &[u8]) -> Result<(), DynamicIssue> {
    let Ok(probe) = serde_json::from_slice::<SchemaProbe>(bytes) else {
        return Ok(());
    };
    if probe.schema.as_deref() == Some(crate::live_reliability::campaign::SUMMARY_SCHEMA) {
        return Err(DynamicIssue::StaticBundleRejected);
    }
    if probe.schema.as_deref() != Some(DYNAMIC_SUMMARY_SCHEMA) {
        return Ok(());
    }
    let summary: DynamicRunSummary = serde_json::from_slice(bytes).map_err(|_| DynamicIssue::Summary)?;
    validate_summary_header(input, run_id, &summary)
}

fn validate_summary_header(
    input: &DynamicInput,
    run_id: &str,
    summary: &DynamicRunSummary,
) -> Result<(), DynamicIssue> {
    if summary.mode == "cassette-replay" {
        return Err(DynamicIssue::CassetteReplayDenied);
    }
    if summary.mode != "live" {
        return Err(DynamicIssue::SummaryMode);
    }
    if is_forbidden_static_profile(&summary.profile_version) {
        return Err(DynamicIssue::StaticProfileRejected);
    }
    if summary.profile_version != DYNAMIC_PROFILE_VERSION {
        return Err(DynamicIssue::SummaryProfile);
    }
    if summary.aspen_rev != input.aspen_rev {
        return Err(DynamicIssue::SummaryRev);
    }
    if summary.environment != input.environment {
        return Err(DynamicIssue::SummaryEnvironment);
    }
    if summary.run_id != run_id {
        return Err(DynamicIssue::SummaryRun);
    }
    if summary.source_binding_ref != input.binding_ref {
        return Err(DynamicIssue::SummaryBinding);
    }
    if summary.classification != BOUNDED_LIVE_VALID {
        return Err(DynamicIssue::SummaryClassification);
    }
    Ok(())
}

/// Re-judges one dynamic run from its listed artifacts against `declaration`.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn check_dynamic_run(
    input: &DynamicInput,
    declaration: &DynamicEnvironmentDeclaration,
    mut artifacts: ListedArtifacts<'_, '_>,
) -> Result<DynamicRunKind, DynamicIssue> {
    let summary_bytes = artifacts.file(SUMMARY_FILE)?.ok_or(DynamicIssue::NoSummary)?;
    let summary: DynamicRunSummary = serde_json::from_slice(&summary_bytes).map_err(|_| DynamicIssue::Summary)?;
    validate_summary_header(input, artifacts.run_id(), &summary)?;
    if let (Some(gap), Some(max)) = (summary.soak_gap_ms, summary.max_soak_gap_ms)
        && gap > max
    {
        return Err(DynamicIssue::SoakGapOrFailure);
    }
    check_rail_and_backend(declaration, &summary.execution_rail, &summary.network_backend)?;

    let selection_bytes = artifacts.file(SELECTION_FILE)?.ok_or(DynamicIssue::Selection)?;
    if crate::live_reliability::campaign::digest(&selection_bytes) != summary.selection_ref {
        return Err(DynamicIssue::SelectionRefMismatch);
    }
    let selection: DynamicRunSelection =
        serde_json::from_slice(&selection_bytes).map_err(|_| DynamicIssue::Selection)?;
    check_selection(input, declaration, artifacts.run_id(), &summary, &selection)?;

    authenticate_member_readiness(input, declaration, &mut artifacts)?;
    authenticate_controller_action(input, declaration, artifacts.run_id(), summary.run_kind, &mut artifacts)?;

    if declaration.placement_readback.required {
        let placement_bytes = artifacts.file(PLACEMENT_FILE)?.ok_or(DynamicIssue::PlacementReadbackMissing)?;
        let placement: PhysicalPlacementReadback =
            serde_json::from_slice(&placement_bytes).map_err(|_| DynamicIssue::ContentMalformed)?;
        verify_physical_placement(declaration, &placement)?;
    }

    if input.class == "dynamic-single-member-disk-loss" && summary.run_kind == DynamicRunKind::VmReboot {
        return Err(DynamicIssue::RebootSubstitutedForDiskLoss);
    }
    if !admissible_dynamic_run_kinds(&input.class).contains(&summary.run_kind) {
        return Err(DynamicIssue::RunKindInadmissible);
    }
    if summary.run_kind == DynamicRunKind::SingleMemberDiskLoss {
        let disk_bytes = artifacts.file(DISK_LOSS_FILE)?.ok_or(DynamicIssue::DiskLossRequired)?;
        let proof: DiskLossRebuildProof =
            serde_json::from_slice(&disk_bytes).map_err(|_| DynamicIssue::ContentMalformed)?;
        verify_disk_loss_proof(declaration, &proof)?;
    }
    if summary.run_kind == DynamicRunKind::DynamicReconfiguration343 {
        let reconfig_bytes = artifacts.file(RECONFIG_FILE)?.ok_or(DynamicIssue::ReconfigurationProofInvalid)?;
        let proof: ReconfigurationProof =
            serde_json::from_slice(&reconfig_bytes).map_err(|_| DynamicIssue::ContentMalformed)?;
        verify_reconfiguration_proof(declaration, &proof)?;
    }
    Ok(summary.run_kind)
}

pub fn check_rail_and_backend(
    declaration: &DynamicEnvironmentDeclaration,
    rail: &str,
    backend: &str,
) -> Result<(), DynamicIssue> {
    if backend == "loopback" {
        return Err(DynamicIssue::LoopbackPathDenied);
    }
    if is_rejected_simulated_backend(backend) {
        return Err(DynamicIssue::SimulatedBackendDenied);
    }
    if rail == "bare-metal" && declaration.execution_rail == ExecutionRail::HermeticNixosVm {
        return Err(DynamicIssue::BareMetalForVmDenied);
    }
    if rail != declaration.execution_rail.as_str() {
        return Err(DynamicIssue::FamilyEnvironmentMismatch);
    }
    Ok(())
}

fn check_selection(
    input: &DynamicInput,
    declaration: &DynamicEnvironmentDeclaration,
    run_id: &str,
    summary: &DynamicRunSummary,
    selection: &DynamicRunSelection,
) -> Result<(), DynamicIssue> {
    if selection.schema != DYNAMIC_SELECTION_SCHEMA || selection.profile_version != DYNAMIC_PROFILE_VERSION {
        return Err(DynamicIssue::Selection);
    }
    if selection.run_id != run_id {
        return Err(DynamicIssue::RunIdentity);
    }
    if selection.environment != input.environment {
        return Err(DynamicIssue::RunEnvironment);
    }
    if selection.source_binding_ref != input.binding_ref {
        return Err(DynamicIssue::RunBinding);
    }
    if selection.aspen_rev != input.aspen_rev || selection.run_kind != summary.run_kind {
        return Err(DynamicIssue::Selection);
    }
    check_rail_and_backend(declaration, &selection.execution_rail, &selection.network_backend)?;
    if let Some(ref supplied_key) = selection.controller_client_public_key
        && supplied_key != &declaration.topology.controller_client_public_key
    {
        return Err(DynamicIssue::SelfSuppliedKeyRejected);
    }
    for host in &selection.hosts {
        if is_loopback_endpoint(&host.endpoint) {
            return Err(DynamicIssue::LoopbackPathDenied);
        }
        if let Some(ref supplied_probe) = host.probe_public_key {
            let declared = declaration.hosts.iter().find(|h| h.node_id == host.node_id);
            if declared.is_none_or(|d| d.probe_public_key != *supplied_probe) {
                return Err(DynamicIssue::SelfSuppliedKeyRejected);
            }
        }
    }
    let selected: BTreeSet<(&str, &str, &str)> = selection
        .hosts
        .iter()
        .map(|h| (h.node_id.as_str(), h.endpoint.as_str(), h.fault_domain.as_str()))
        .collect();
    let declared_endpoints: Vec<(String, String, String)> = declaration
        .hosts
        .iter()
        .map(|h| (h.node_id.clone(), h.endpoint(), h.fault_domain.clone()))
        .collect();
    let declared: BTreeSet<(&str, &str, &str)> =
        declared_endpoints.iter().map(|(n, e, f)| (n.as_str(), e.as_str(), f.as_str())).collect();
    if selected != declared {
        return Err(DynamicIssue::Cohort);
    }
    Ok(())
}

fn authenticate_member_readiness(
    input: &DynamicInput,
    declaration: &DynamicEnvironmentDeclaration,
    artifacts: &mut ListedArtifacts<'_, '_>,
) -> Result<(), DynamicIssue> {
    for host in &declaration.hosts {
        let filename = format!("readiness/{}.json", host.member);
        let bytes = artifacts.file(&filename)?.ok_or(DynamicIssue::ReadinessSignature)?;
        let proof: DynamicMemberReadiness =
            serde_json::from_slice(&bytes).map_err(|_| DynamicIssue::ContentMalformed)?;
        if is_loopback_endpoint(&proof.endpoint) {
            return Err(DynamicIssue::LoopbackPathDenied);
        }
        if proof.source_binding_ref != input.binding_ref {
            return Err(DynamicIssue::RunBinding);
        }
        let expected_endpoint = host.endpoint();
        if proof.node_id != host.node_id || proof.endpoint != expected_endpoint {
            return Err(DynamicIssue::Cohort);
        }
        let challenge = Challenge {
            nonce: proof.signed_probe.challenge.nonce,
            node_id: host.node_id.clone(),
            endpoint: expected_endpoint,
            source_binding_ref: input.binding_ref.clone(),
            startup_ref: proof.startup_ref.clone(),
            health_ref: proof.health_ref.clone(),
        };
        crate::live_reliability::authority::verify_peer_probe(&host.probe_public_key, &proof.signed_probe, &challenge)
            .map_err(|_| DynamicIssue::ReadinessSignature)?;
    }
    Ok(())
}

fn authenticate_controller_action(
    input: &DynamicInput,
    declaration: &DynamicEnvironmentDeclaration,
    run_id: &str,
    run_kind: DynamicRunKind,
    artifacts: &mut ListedArtifacts<'_, '_>,
) -> Result<(), DynamicIssue> {
    let bytes = artifacts.file(CONTROLLER_ACTION_FILE)?.ok_or(DynamicIssue::ControllerSignature)?;
    let action: DynamicControllerAction = serde_json::from_slice(&bytes).map_err(|_| DynamicIssue::ContentMalformed)?;
    if action.payload.run_id != run_id
        || action.payload.environment != input.environment
        || action.payload.source_binding_ref != input.binding_ref
        || action.payload.run_kind != run_kind
    {
        return Err(DynamicIssue::ControllerSignature);
    }
    crate::live_reliability::authority::verify_invocation(
        &declaration.topology.controller_client_public_key,
        &action.payload,
        &action.authorization,
    )
    .map_err(|_| DynamicIssue::ControllerSignature)
}

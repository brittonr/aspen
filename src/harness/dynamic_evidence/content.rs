//! Bounded <=128 MiB per-run content re-read and independent content judges for
//! `live-raft-dynamic-v1` runs: verifies `summary.json`, `selection.json` / `selection_ref`,
//! declaration-keyed readiness probes and controller invocations, physical placement readback,
//! `3 -> 4 -> 3` reconfiguration proof, and mandatory `single-member-disk-loss` proof.

pub use super::content_model::*;
pub use super::placement::*;

/// On-demand bounded artifact reader for one dynamic run, verifying exact BLAKE3 digests on every
/// re-read and enforcing the `<=128 MiB` per-run judged byte budget.
pub struct ListedArtifacts<'a, 'r> {
    run_id: &'a str,
    listed: std::collections::BTreeMap<&'a str, &'a str>,
    read: &'a mut super::bundle::DynamicReader<'r>,
    remaining: u64,
}

impl<'a, 'r> ListedArtifacts<'a, 'r> {
    pub fn of(
        run: &'a super::bundle::DynamicRun<crate::live_reliability::campaign::bundle::Artifact>,
        read: &'a mut super::bundle::DynamicReader<'r>,
        judged_bytes: u64,
    ) -> Self {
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

    pub fn file(&mut self, name: &str) -> Result<Option<Vec<u8>>, super::issue::DynamicIssue> {
        let Some(&expected_digest) = self.listed.get(name) else {
            return Ok(None);
        };
        let bytes = (self.read)(&format!("{}/{name}", self.run_id))?;
        if crate::live_reliability::campaign::digest(&bytes) != expected_digest {
            return Err(super::issue::DynamicIssue::Digest);
        }
        self.remaining =
            self.remaining.checked_sub(bytes.len() as u64).ok_or(super::issue::DynamicIssue::JudgedBytes)?;
        Ok(Some(bytes))
    }
}

#[derive(serde::Deserialize)]
struct SchemaProbe {
    schema: Option<String>,
}

/// Validates any retained dynamic campaign summary encountered during digesting.
pub fn check_summary_bytes(
    input: &super::bundle::DynamicInput,
    run_id: &str,
    bytes: &[u8],
) -> Result<(), super::issue::DynamicIssue> {
    let Ok(probe) = serde_json::from_slice::<SchemaProbe>(bytes) else {
        return Ok(());
    };
    if probe.schema.as_deref() == Some(crate::live_reliability::campaign::SUMMARY_SCHEMA) {
        return Err(super::issue::DynamicIssue::StaticBundleRejected);
    }
    if probe.schema.as_deref() != Some(super::classes::DYNAMIC_SUMMARY_SCHEMA) {
        return Ok(());
    }
    let summary: DynamicRunSummary = serde_json::from_slice(bytes).map_err(|_| super::issue::DynamicIssue::Summary)?;
    validate_summary_header(input, run_id, &summary)
}

fn validate_summary_header(
    input: &super::bundle::DynamicInput,
    run_id: &str,
    summary: &DynamicRunSummary,
) -> Result<(), super::issue::DynamicIssue> {
    if summary.mode == "cassette-replay" {
        return Err(super::issue::DynamicIssue::CassetteReplayDenied);
    }
    if summary.mode != "live" {
        return Err(super::issue::DynamicIssue::SummaryMode);
    }
    if super::classes::is_forbidden_static_profile(&summary.profile_version) {
        return Err(super::issue::DynamicIssue::StaticProfileRejected);
    }
    if summary.profile_version != super::classes::DYNAMIC_PROFILE_VERSION {
        return Err(super::issue::DynamicIssue::SummaryProfile);
    }
    if summary.aspen_rev != input.aspen_rev {
        return Err(super::issue::DynamicIssue::SummaryRev);
    }
    if summary.environment != input.environment {
        return Err(super::issue::DynamicIssue::SummaryEnvironment);
    }
    if summary.run_id != run_id {
        return Err(super::issue::DynamicIssue::SummaryRun);
    }
    if summary.source_binding_ref != input.binding_ref {
        return Err(super::issue::DynamicIssue::SummaryBinding);
    }
    if summary.classification != BOUNDED_LIVE_VALID {
        return Err(super::issue::DynamicIssue::SummaryClassification);
    }
    Ok(())
}

/// Re-judges one dynamic run from its listed artifacts against `declaration`.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn check_dynamic_run(
    input: &super::bundle::DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    mut artifacts: ListedArtifacts<'_, '_>,
) -> Result<super::classes::DynamicRunKind, super::issue::DynamicIssue> {
    let summary_bytes = artifacts.file(SUMMARY_FILE)?.ok_or(super::issue::DynamicIssue::NoSummary)?;
    let summary: DynamicRunSummary =
        serde_json::from_slice(&summary_bytes).map_err(|_| super::issue::DynamicIssue::Summary)?;
    validate_summary_header(input, artifacts.run_id(), &summary)?;
    if let (Some(gap), Some(max)) = (summary.soak_gap_ms, summary.max_soak_gap_ms)
        && gap > max
    {
        return Err(super::issue::DynamicIssue::SoakGapOrFailure);
    }
    check_rail_and_backend(declaration, &summary.execution_rail, &summary.network_backend)?;

    let selection_bytes = artifacts.file(SELECTION_FILE)?.ok_or(super::issue::DynamicIssue::Selection)?;
    if crate::live_reliability::campaign::digest(&selection_bytes) != summary.selection_ref {
        return Err(super::issue::DynamicIssue::SelectionRefMismatch);
    }
    let selection: DynamicRunSelection =
        serde_json::from_slice(&selection_bytes).map_err(|_| super::issue::DynamicIssue::Selection)?;
    check_selection(input, declaration, artifacts.run_id(), &summary, &selection)?;

    authenticate_member_readiness(input, declaration, &mut artifacts)?;
    authenticate_controller_action(input, declaration, artifacts.run_id(), summary.run_kind, &mut artifacts)?;

    if declaration.placement_readback.required {
        let placement_bytes =
            artifacts.file(PLACEMENT_FILE)?.ok_or(super::issue::DynamicIssue::PlacementReadbackMissing)?;
        let placement: PhysicalPlacementReadback =
            serde_json::from_slice(&placement_bytes).map_err(|_| super::issue::DynamicIssue::ContentMalformed)?;
        verify_physical_placement(declaration, &placement)?;
    }

    if input.class == "dynamic-single-member-disk-loss" && summary.run_kind == super::classes::DynamicRunKind::VmReboot
    {
        return Err(super::issue::DynamicIssue::RebootSubstitutedForDiskLoss);
    }
    if !super::classes::admissible_dynamic_run_kinds(&input.class).contains(&summary.run_kind) {
        return Err(super::issue::DynamicIssue::RunKindInadmissible);
    }
    if summary.run_kind == super::classes::DynamicRunKind::SingleMemberDiskLoss {
        let disk_bytes = artifacts.file(DISK_LOSS_FILE)?.ok_or(super::issue::DynamicIssue::DiskLossRequired)?;
        let proof: DiskLossRebuildProof =
            serde_json::from_slice(&disk_bytes).map_err(|_| super::issue::DynamicIssue::ContentMalformed)?;
        verify_disk_loss_proof(declaration, &proof)?;
    }
    if summary.run_kind == super::classes::DynamicRunKind::DynamicReconfiguration343 {
        let reconfig_bytes =
            artifacts.file(RECONFIG_FILE)?.ok_or(super::issue::DynamicIssue::ReconfigurationProofInvalid)?;
        let proof: ReconfigurationProof =
            serde_json::from_slice(&reconfig_bytes).map_err(|_| super::issue::DynamicIssue::ContentMalformed)?;
        verify_reconfiguration_proof(declaration, &proof)?;
    }
    Ok(summary.run_kind)
}

pub fn check_rail_and_backend(
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    rail: &str,
    backend: &str,
) -> Result<(), super::issue::DynamicIssue> {
    if backend == "loopback" {
        return Err(super::issue::DynamicIssue::LoopbackPathDenied);
    }
    if super::classes::is_rejected_simulated_backend(backend) {
        return Err(super::issue::DynamicIssue::SimulatedBackendDenied);
    }
    if rail == "bare-metal" && declaration.execution_rail == super::declaration::ExecutionRail::HermeticNixosVm {
        return Err(super::issue::DynamicIssue::BareMetalForVmDenied);
    }
    if rail != declaration.execution_rail.as_str() {
        return Err(super::issue::DynamicIssue::FamilyEnvironmentMismatch);
    }
    Ok(())
}

fn check_selection(
    input: &super::bundle::DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    run_id: &str,
    summary: &DynamicRunSummary,
    selection: &DynamicRunSelection,
) -> Result<(), super::issue::DynamicIssue> {
    if selection.schema != super::classes::DYNAMIC_SELECTION_SCHEMA
        || selection.profile_version != super::classes::DYNAMIC_PROFILE_VERSION
    {
        return Err(super::issue::DynamicIssue::Selection);
    }
    if selection.run_id != run_id {
        return Err(super::issue::DynamicIssue::RunIdentity);
    }
    if selection.environment != input.environment {
        return Err(super::issue::DynamicIssue::RunEnvironment);
    }
    if selection.source_binding_ref != input.binding_ref {
        return Err(super::issue::DynamicIssue::RunBinding);
    }
    if selection.aspen_rev != input.aspen_rev || selection.run_kind != summary.run_kind {
        return Err(super::issue::DynamicIssue::Selection);
    }
    check_rail_and_backend(declaration, &selection.execution_rail, &selection.network_backend)?;
    if let Some(ref supplied_key) = selection.controller_client_public_key
        && supplied_key != &declaration.topology.controller_client_public_key
    {
        return Err(super::issue::DynamicIssue::SelfSuppliedKeyRejected);
    }
    for host in &selection.hosts {
        if is_loopback_endpoint(&host.endpoint) {
            return Err(super::issue::DynamicIssue::LoopbackPathDenied);
        }
        if let Some(ref supplied_probe) = host.probe_public_key {
            let declared = declaration.hosts.iter().find(|h| h.node_id == host.node_id);
            if declared.is_none_or(|d| d.probe_public_key != *supplied_probe) {
                return Err(super::issue::DynamicIssue::SelfSuppliedKeyRejected);
            }
        }
    }
    let selected: std::collections::BTreeSet<(&str, &str, &str)> = selection
        .hosts
        .iter()
        .map(|h| (h.node_id.as_str(), h.endpoint.as_str(), h.fault_domain.as_str()))
        .collect();
    let declared_endpoints: Vec<(String, String, String)> = declaration
        .hosts
        .iter()
        .map(|h| (h.node_id.clone(), h.endpoint(), h.fault_domain.clone()))
        .collect();
    let declared: std::collections::BTreeSet<(&str, &str, &str)> =
        declared_endpoints.iter().map(|(n, e, f)| (n.as_str(), e.as_str(), f.as_str())).collect();
    if selected != declared {
        return Err(super::issue::DynamicIssue::Cohort);
    }
    Ok(())
}

fn authenticate_member_readiness(
    input: &super::bundle::DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    artifacts: &mut ListedArtifacts<'_, '_>,
) -> Result<(), super::issue::DynamicIssue> {
    for host in &declaration.hosts {
        let filename = format!("readiness/{}.json", host.member);
        let bytes = artifacts.file(&filename)?.ok_or(super::issue::DynamicIssue::ReadinessSignature)?;
        let proof: DynamicMemberReadiness =
            serde_json::from_slice(&bytes).map_err(|_| super::issue::DynamicIssue::ContentMalformed)?;
        if is_loopback_endpoint(&proof.endpoint) {
            return Err(super::issue::DynamicIssue::LoopbackPathDenied);
        }
        if proof.source_binding_ref != input.binding_ref {
            return Err(super::issue::DynamicIssue::RunBinding);
        }
        let expected_endpoint = host.endpoint();
        if proof.node_id != host.node_id || proof.endpoint != expected_endpoint {
            return Err(super::issue::DynamicIssue::Cohort);
        }
        let challenge = crate::live_reliability::authority::Challenge {
            nonce: proof.signed_probe.challenge.nonce,
            node_id: host.node_id.clone(),
            endpoint: expected_endpoint,
            source_binding_ref: input.binding_ref.clone(),
            startup_ref: proof.startup_ref.clone(),
            health_ref: proof.health_ref.clone(),
        };
        crate::live_reliability::authority::verify_peer_probe(&host.probe_public_key, &proof.signed_probe, &challenge)
            .map_err(|_| super::issue::DynamicIssue::ReadinessSignature)?;
    }
    Ok(())
}

fn authenticate_controller_action(
    input: &super::bundle::DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    run_id: &str,
    run_kind: super::classes::DynamicRunKind,
    artifacts: &mut ListedArtifacts<'_, '_>,
) -> Result<(), super::issue::DynamicIssue> {
    let bytes = artifacts.file(CONTROLLER_ACTION_FILE)?.ok_or(super::issue::DynamicIssue::ControllerSignature)?;
    let action: DynamicControllerAction =
        serde_json::from_slice(&bytes).map_err(|_| super::issue::DynamicIssue::ContentMalformed)?;
    if action.payload.run_id != run_id
        || action.payload.environment != input.environment
        || action.payload.source_binding_ref != input.binding_ref
        || action.payload.run_kind != run_kind
    {
        return Err(super::issue::DynamicIssue::ControllerSignature);
    }
    crate::live_reliability::authority::verify_invocation(
        &declaration.topology.controller_client_public_key,
        &action.payload,
        &action.authorization,
    )
    .map_err(|_| super::issue::DynamicIssue::ControllerSignature)
}

//! Bounded <=128 MiB per-run content re-read and independent content judges for
//! `live-raft-dynamic-v1` runs: verifies `summary.json`, `selection.json` / `selection_ref`,
//! declaration-keyed readiness probes and controller invocations, physical placement readback,
//! `3 -> 4 -> 3` reconfiguration proof, and mandatory `single-member-disk-loss` proof.

pub use super::super::content_model::*;
pub use super::super::placement::*;

/// On-demand bounded artifact reader for one dynamic run, verifying exact BLAKE3 digests on every
/// re-read and enforcing the `<=128 MiB` per-run judged byte budget.
pub struct ListedArtifacts<'a, 'r> {
    run_id: &'a str,
    listed: std::collections::BTreeMap<&'a str, &'a str>,
    read: &'a mut super::super::bundle::DynamicReader<'r>,
    remaining: u64,
}

impl<'a, 'r> ListedArtifacts<'a, 'r> {
    pub fn of(
        run: &'a super::super::bundle::DynamicRun<crate::live_reliability::campaign::bundle::Artifact>,
        read: &'a mut super::super::bundle::DynamicReader<'r>,
        judged_bytes: u64,
    ) -> Self {
        let listed = run
            .artifacts
            .iter()
            .filter_map(|artifact| {
                let inside = artifact.path.strip_prefix(run.run_id.as_str())?.strip_prefix('/')?;
                Some((inside, artifact.digest_ref.as_str()))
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

    pub fn file(&mut self, name: &str) -> Result<Option<Vec<u8>>, super::super::issue::DynamicIssue> {
        let Some(&expected_digest) = self.listed.get(name) else {
            return Ok(None);
        };
        let bytes = (self.read)(&format!("{}/{name}", self.run_id))?;
        if crate::live_reliability::campaign::digest(&bytes) != expected_digest {
            return Err(super::super::issue::DynamicIssue::Digest);
        }
        self.remaining = self
            .remaining
            .checked_sub(bytes.len() as u64)
            .ok_or(super::super::issue::DynamicIssue::JudgedBytes)?;
        Ok(Some(bytes))
    }
}

#[derive(serde::Deserialize)]
struct SchemaProbe {
    schema: Option<String>,
}

/// Validates any retained dynamic campaign summary encountered during digesting.
pub fn check_summary_bytes(
    input: &super::super::bundle::DynamicInput,
    run_id: &str,
    bytes: &[u8],
) -> Result<(), super::super::issue::DynamicIssue> {
    let Ok(probe) = serde_json::from_slice::<SchemaProbe>(bytes) else {
        return Ok(());
    };
    if probe.schema.as_deref() == Some(crate::live_reliability::campaign::SUMMARY_SCHEMA) {
        return Err(super::super::issue::DynamicIssue::StaticBundleRejected);
    }
    if probe.schema.as_deref() != Some(super::super::classes::DYNAMIC_SUMMARY_SCHEMA) {
        return Ok(());
    }
    let summary: DynamicRunSummary =
        serde_json::from_slice(bytes).map_err(|_| super::super::issue::DynamicIssue::Summary)?;
    validate_summary_header(input, run_id, &summary)
}

fn validate_summary_header(
    input: &super::super::bundle::DynamicInput,
    run_id: &str,
    summary: &DynamicRunSummary,
) -> Result<(), super::super::issue::DynamicIssue> {
    if summary.mode == "cassette-replay" {
        return Err(super::super::issue::DynamicIssue::CassetteReplayDenied);
    }
    if summary.mode != "live" {
        return Err(super::super::issue::DynamicIssue::SummaryMode);
    }
    if super::super::classes::is_forbidden_static_profile(&summary.profile_version) {
        return Err(super::super::issue::DynamicIssue::StaticProfileRejected);
    }
    if summary.profile_version != super::super::classes::DYNAMIC_PROFILE_VERSION {
        return Err(super::super::issue::DynamicIssue::SummaryProfile);
    }
    if summary.aspen_rev != input.aspen_rev {
        return Err(super::super::issue::DynamicIssue::SummaryRev);
    }
    if summary.environment != input.environment {
        return Err(super::super::issue::DynamicIssue::SummaryEnvironment);
    }
    if summary.run_id != run_id {
        return Err(super::super::issue::DynamicIssue::SummaryRun);
    }
    if summary.source_binding_ref != input.binding_ref {
        return Err(super::super::issue::DynamicIssue::SummaryBinding);
    }
    if summary.classification != BOUNDED_LIVE_VALID {
        return Err(super::super::issue::DynamicIssue::SummaryClassification);
    }
    debug_assert_eq!(summary.mode, "live");
    debug_assert_eq!(summary.run_id, run_id);
    Ok(())
}

/// Re-judges one dynamic run from its listed artifacts against `declaration`.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn check_dynamic_run(
    input: &super::super::bundle::DynamicInput,
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    mut artifacts: ListedArtifacts<'_, '_>,
) -> Result<super::super::classes::DynamicRunKind, super::super::issue::DynamicIssue> {
    let summary_bytes = artifacts.file(SUMMARY_FILE)?.ok_or(super::super::issue::DynamicIssue::NoSummary)?;
    let summary: DynamicRunSummary =
        serde_json::from_slice(&summary_bytes).map_err(|_| super::super::issue::DynamicIssue::Summary)?;
    validate_summary_header(input, artifacts.run_id(), &summary)?;
    if let (Some(gap), Some(max)) = (summary.soak_gap_ms, summary.max_soak_gap_ms)
        && gap > max
    {
        return Err(super::super::issue::DynamicIssue::SoakGapOrFailure);
    }
    check_rail_and_backend(declaration, TransportIdentity {
        rail: &summary.execution_rail,
        backend: &summary.network_backend,
    })?;

    let selection_bytes = artifacts.file(SELECTION_FILE)?.ok_or(super::super::issue::DynamicIssue::Selection)?;
    if crate::live_reliability::campaign::digest(&selection_bytes) != summary.selection_ref {
        return Err(super::super::issue::DynamicIssue::SelectionRefMismatch);
    }
    let selection: DynamicRunSelection =
        serde_json::from_slice(&selection_bytes).map_err(|_| super::super::issue::DynamicIssue::Selection)?;
    super::probes::check_selection(input, declaration, artifacts.run_id(), &summary, &selection)?;

    super::probes::authenticate_member_readiness(input, declaration, &mut artifacts)?;
    super::probes::authenticate_controller_action(
        input,
        declaration,
        artifacts.run_id(),
        summary.run_kind,
        &mut artifacts,
    )?;

    if declaration.placement_readback.required {
        let placement_bytes =
            artifacts.file(PLACEMENT_FILE)?.ok_or(super::super::issue::DynamicIssue::PlacementReadbackMissing)?;
        let placement: PhysicalPlacementReadback = serde_json::from_slice(&placement_bytes)
            .map_err(|_| super::super::issue::DynamicIssue::ContentMalformed)?;
        verify_physical_placement(declaration, &placement)?;
    }

    if input.class == "dynamic-single-member-disk-loss"
        && summary.run_kind == super::super::classes::DynamicRunKind::VmReboot
    {
        return Err(super::super::issue::DynamicIssue::RebootSubstitutedForDiskLoss);
    }
    if !super::super::classes::admissible_dynamic_run_kinds(&input.class).contains(&summary.run_kind) {
        return Err(super::super::issue::DynamicIssue::RunKindInadmissible);
    }
    if summary.run_kind == super::super::classes::DynamicRunKind::SingleMemberDiskLoss {
        let disk_bytes = artifacts.file(DISK_LOSS_FILE)?.ok_or(super::super::issue::DynamicIssue::DiskLossRequired)?;
        let proof: DiskLossRebuildProof =
            serde_json::from_slice(&disk_bytes).map_err(|_| super::super::issue::DynamicIssue::ContentMalformed)?;
        verify_disk_loss_proof(declaration, &proof)?;
    }
    if summary.run_kind == super::super::classes::DynamicRunKind::DynamicReconfiguration343 {
        let reconfig_bytes = artifacts
            .file(RECONFIG_FILE)?
            .ok_or(super::super::issue::DynamicIssue::ReconfigurationProofInvalid)?;
        let proof: ReconfigurationProof =
            serde_json::from_slice(&reconfig_bytes).map_err(|_| super::super::issue::DynamicIssue::ContentMalformed)?;
        verify_reconfiguration_proof(declaration, &proof)?;
    }
    debug_assert_eq!(summary.run_id, artifacts.run_id());
    debug_assert!(!summary_bytes.is_empty());
    Ok(summary.run_kind)
}

#[derive(Clone, Copy)]
pub struct TransportIdentity<'a> {
    pub rail: &'a str,
    pub backend: &'a str,
}

pub fn check_rail_and_backend(
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    identity: TransportIdentity<'_>,
) -> Result<(), super::super::issue::DynamicIssue> {
    if identity.backend == "loopback" {
        return Err(super::super::issue::DynamicIssue::LoopbackPathDenied);
    }
    if super::super::classes::is_rejected_simulated_backend(identity.backend) {
        return Err(super::super::issue::DynamicIssue::SimulatedBackendDenied);
    }
    if identity.rail == "bare-metal"
        && declaration.execution_rail == super::super::declaration::ExecutionRail::HermeticNixosVm
    {
        return Err(super::super::issue::DynamicIssue::BareMetalForVmDenied);
    }
    if identity.rail != declaration.execution_rail.as_str() {
        return Err(super::super::issue::DynamicIssue::FamilyEnvironmentMismatch);
    }
    Ok(())
}

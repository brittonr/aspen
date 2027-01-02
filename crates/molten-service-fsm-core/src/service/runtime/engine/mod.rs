//! The demand runner: starts every admitted demand whose dependencies are ready, pass by pass,
//! over one dataspace `RuntimeState`, and denies or parks the rest.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod outcomes;
mod outputs;

use alloc::collections::*;

use molten_preserves_core::build::*;

use self::outcomes::*;
use self::outputs::*;
use super::codec::read::*;
use super::codec::values::*;
use super::model::*;
use crate::denial::*;
use crate::phases::*;
use crate::roster::*;

type ManifestMap = BTreeMap<String, UnitManifest>;

struct RunCtx<'a> {
    evidence: &'a EvidenceInput,
    manifests: &'a ManifestMap,
    ready_statuses: BTreeMap<String, String>,
    artifacts: Artifacts,
    runtime: molten_dataspace_core::dataspace::RuntimeState,
}

struct PassResult {
    pending: Vec<UnitDemand>,
    is_progress_made: bool,
}

#[octet::sealed_enum]
enum StepOutcome {
    Started,
    Finished,
    Pending(UnitDemand),
}

impl<'a> RunCtx<'a> {
    fn new(suite: &'a Suite, manifests: &'a ManifestMap) -> Result<Self> {
        let ready_statuses = ready_status_map(&suite.statuses)?;
        let statuses = suite.statuses.iter().map(|status| status.value.clone()).collect::<Vec<_>>();
        Ok(Self {
            evidence: &suite.evidence,
            manifests,
            ready_statuses,
            artifacts: Artifacts::new(statuses),
            runtime: molten_dataspace_core::dataspace::RuntimeState::new(1),
        })
    }

    fn run_demands(&mut self, mut pending: Vec<UnitDemand>, is_cycle_present: bool) -> Result<()> {
        let mut passes = 0usize;
        while !pending.is_empty() && !is_cycle_present {
            passes = next_pass_count(passes)?;
            let pass = self.run_pass(pending)?;
            pending = pass.pending;
            if !pass.is_progress_made {
                break;
            }
        }
        self.finish_pending(pending, is_cycle_present)
    }

    fn run_pass(&mut self, pending: Vec<UnitDemand>) -> Result<PassResult> {
        let mut next_pending = Vec::with_capacity(pending.len());
        let mut is_progress_made = false;
        for demand in pending {
            match self.step(demand)? {
                StepOutcome::Started => is_progress_made = true,
                StepOutcome::Finished => {}
                StepOutcome::Pending(demand) => next_pending.push(demand),
            }
        }
        Ok(PassResult {
            pending: next_pending,
            is_progress_made,
        })
    }

    fn step(&mut self, demand: UnitDemand) -> Result<StepOutcome> {
        let Some(manifest) = self.manifests.get(&demand.service_id) else {
            self.artifacts.push_outcome(missing_manifest_outcome(&demand)?)?;
            return Ok(StepOutcome::Finished);
        };
        if manifest_ref_mismatch(&demand, manifest) {
            let diagnostic = "demand manifest ref does not match resolved manifest";
            self.artifacts
                .push_outcome(receipt_outcome(&demand, Some(manifest), ["start", "deny"], diagnostic)?)?;
            return Ok(StepOutcome::Finished);
        }
        let dependency_status_refs = dependency_status_refs(manifest, &self.ready_statuses);
        if dependency_status_refs.len() != manifest.dependencies.len() {
            return Ok(StepOutcome::Pending(demand));
        }
        let admission_diagnostics = startup_admission_diagnostics(self.evidence);
        if !admission_diagnostics.is_empty() {
            let diagnostic = admission_diagnostics.join("; ");
            self.artifacts
                .push_outcome(receipt_outcome(&demand, Some(manifest), ["start", "deny"], &diagnostic)?)?;
            return Ok(StepOutcome::Finished);
        }
        let outcome = start_outcome(&mut self.runtime, StartInput {
            evidence: self.evidence,
            demand: &demand,
            manifest,
            dependency_status_refs,
        })?;
        self.track_ready_status(&outcome)?;
        self.artifacts.push_outcome(outcome)?;
        debug_assert!(admission_diagnostics.is_empty());
        debug_assert!(self.ready_statuses.contains_key(&manifest.service_id));
        Ok(StepOutcome::Started)
    }

    fn track_ready_status(&mut self, outcome: &DemandOutcome) -> Result<()> {
        if let Some(status) = outcome.status.as_ref() {
            let parsed = parse_unit_status(status)?;
            self.ready_statuses.insert(parsed.service_id, parsed.status_ref);
        }
        Ok(())
    }

    fn finish_pending(&mut self, pending: Vec<UnitDemand>, is_cycle_present: bool) -> Result<()> {
        for demand in pending {
            let manifest = self.manifests.get(&demand.service_id);
            let outcome = if is_cycle_present {
                receipt_outcome(&demand, manifest, ["dependency-wait", "deny"], "dependency cycle detected")?
            } else {
                receipt_outcome(
                    &demand,
                    manifest,
                    ["dependency-wait", "diagnostic"],
                    "required service dependency is not ready",
                )?
            };
            self.artifacts.push_outcome(outcome)?;
        }
        Ok(())
    }
}

/// Runs a parsed suite: starts its demands in service and demand-ref order, each once its
/// dependencies are ready, and reports every record it emitted.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn run_suite(suite: &Suite) -> Result<Run> {
    let manifests = manifest_map(&suite.manifests)?;
    let is_cycle_present = dependency_cycle_exists(&manifests)?;
    let mut context = RunCtx::new(suite, &manifests)?;
    context.run_demands(sorted_demands(&suite.demands), is_cycle_present)?;
    Ok(finish_runtime_run(suite, context.artifacts))
}

fn manifest_map(manifests: &[UnitManifest]) -> Result<ManifestMap> {
    let mut mapped = BTreeMap::new();
    for manifest in manifests {
        if mapped.insert(manifest.service_id.clone(), manifest.clone()).is_some() {
            return Err(denial(format!("duplicate service manifest for {}", manifest.service_id)));
        }
    }
    Ok(mapped)
}

fn sorted_demands(demands: &[UnitDemand]) -> Vec<UnitDemand> {
    let mut sorted = demands.to_vec();
    sorted.sort_by(|left, right| {
        left.service_id.cmp(&right.service_id).then_with(|| left.demand_ref.cmp(&right.demand_ref))
    });
    sorted
}

fn next_pass_count(passes: usize) -> Result<usize> {
    let next = passes.checked_add(1).ok_or_else(|| denial("service dependency pass count overflow"))?;
    if next > MAX_DEPENDENCY_PASSES {
        return Err(denial("service dependency evaluation exceeded pass bound"));
    }
    Ok(next)
}

fn finish_runtime_run(suite: &Suite, artifacts: Artifacts) -> Run {
    let report = report_value(ReportValueInput {
        suite_value: &suite.value,
        lifecycle_receipts: artifacts.lifecycle_receipts.as_slice(),
        statuses: artifacts.statuses.as_slice(),
        readiness_assertions: artifacts.readiness_assertions.as_slice(),
        replay_identities: artifacts.replay_identities.as_slice(),
        turn_contexts: artifacts.turn_contexts.as_slice(),
    });
    let report_ref = canonical_hash(&report);
    debug_assert!(!suite.suite_ref.is_empty());
    debug_assert!(!report_ref.is_empty());
    Run {
        suite_ref: suite.suite_ref.clone(),
        suite_value: suite.value.clone(),
        report_ref,
        lifecycle_receipts: artifacts.lifecycle_receipts.into_values(),
        statuses: artifacts.statuses.into_values(),
        readiness_assertions: artifacts.readiness_assertions.into_values(),
        replay_identities: artifacts.replay_identities.into_values(),
        turn_contexts: artifacts.turn_contexts.into_values(),
        value: report,
    }
}

fn ready_status_map(statuses: &[UnitStatus]) -> Result<BTreeMap<String, String>> {
    let mut ready = BTreeMap::new();
    for status in statuses {
        let assertions = project_readiness_state(&status.state)?;
        if assertions.contains_ready() && ready.insert(status.service_id.clone(), status.status_ref.clone()).is_some() {
            return Err(denial(format!("duplicate ready service status for {}", status.service_id)));
        }
    }
    Ok(ready)
}

fn dependency_status_refs(manifest: &UnitManifest, ready_statuses: &BTreeMap<String, String>) -> Vec<String> {
    manifest
        .dependencies
        .iter()
        .filter_map(|service_id| ready_statuses.get(service_id).cloned())
        .collect()
}

fn manifest_ref_mismatch(demand: &UnitDemand, manifest: &UnitManifest) -> bool {
    demand.manifest_ref.as_ref().is_some_and(|manifest_ref| manifest_ref != &manifest.manifest_ref)
}

// r[impl molten.sam_service_demand_runtime.spec.dependency_resolution]
fn dependency_cycle_exists(manifests: &ManifestMap) -> Result<bool> {
    for (service_id, manifest) in manifests {
        if dependency_reaches(manifests, service_id, manifest.dependencies.clone())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether walking the dependency graph from `stack` reaches `service_id`.
fn dependency_reaches(manifests: &ManifestMap, service_id: &str, mut stack: Vec<String>) -> Result<bool> {
    let mut seen = BTreeSet::new();
    while let Some(next) = stack.pop() {
        if next == service_id {
            return Ok(true);
        }
        if !seen.insert(next.clone()) {
            continue;
        }
        if seen.len() > MAX_RUNTIME_ITEMS {
            return Err(denial("service dependency graph exceeds bound"));
        }
        if let Some(manifest) = manifests.get(&next) {
            stack.extend(manifest.dependencies.iter().cloned());
        }
    }
    Ok(false)
}

fn startup_admission_diagnostics(evidence: &EvidenceInput) -> Vec<String> {
    let required = [
        (evidence.authority_refs.is_empty(), "missing startup authority evidence"),
        (evidence.policy_refs.is_empty(), "missing startup policy evidence"),
        (evidence.resource_refs.is_empty(), "missing startup resource evidence"),
        (evidence.effect_profile_refs.is_empty(), "missing startup effect-handle evidence"),
        (evidence.source_gate_refs.is_empty(), "missing strict source-gate evidence"),
    ];
    required
        .into_iter()
        .filter(|(is_missing, _)| *is_missing)
        .map(|(_, diagnostic)| diagnostic.to_string())
        .collect()
}

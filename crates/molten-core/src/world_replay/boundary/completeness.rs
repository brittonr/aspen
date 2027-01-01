use super::super::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The admitted observation boundary of one replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackObservationAdmission {
    pub inventory_ref: String,
    pub ledger_ref: String,
    /// The last recorded slot, as (step, logical position).
    pub horizon: Option<(u64, u64)>,
    /// The recorded observations of external mutations, returned sealed.
    pub sealed_effect_refs: Vec<String>,
    pub recorded_observations: u32,
    pub deterministic_sources: u32,
    pub simulated_sources: u32,
    pub recorded_sources: u32,
    pub opaque_diagnostic_refs: Vec<String>,
}

/// Admit the observation boundary of `trace`, or return every blocker.
///
/// A blocker cannot be waived: replay success requires an empty list.
// r[impl molten.world_replay_boundary.completeness]
pub fn admit_playback_observations(
    boundary: &PlaybackSightingEdge,
    trace: &PlaybackTransitionTrail,
) -> Result<PlaybackObservationAdmission, Vec<PlaybackEdgeBlocker>> {
    let mut blockers = validate_playback_source_manifest(&boundary.inventory);
    blockers.extend(binding_blockers(boundary, trace));
    blockers.extend(source_reach_blockers(&boundary.inventory, &boundary.ledger, trace));
    blockers.extend(observation_blockers(&boundary.inventory, &boundary.ledger));
    blockers.extend(opaque_blockers(&boundary.inventory, &boundary.opaque_diagnostics));
    blockers.sort();
    blockers.dedup();
    if !blockers.is_empty() {
        blockers.truncate(MAX_REPLAY_BOUNDARY_BLOCKERS);
        return Err(blockers);
    }
    admission(boundary)
}

fn binding_blockers(boundary: &PlaybackSightingEdge, trace: &PlaybackTransitionTrail) -> Vec<PlaybackEdgeBlocker> {
    let ledger = &boundary.ledger;
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    if boundary.inventory.profile_ref != trace.profile.profile_ref.as_str() {
        blockers.push(PlaybackEdgeBlocker::ProfileDrift);
    }
    if ledger.schema != REPLAY_OBSERVATION_LEDGER_SCHEMA {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("ledger-schema"));
    }
    if ledger.inventory_ref != boundary.inventory.inventory_ref {
        blockers.push(PlaybackEdgeBlocker::LedgerBindingMismatch("inventory"));
    }
    if ledger.trace_ref != trace.trace_ref {
        blockers.push(PlaybackEdgeBlocker::LedgerBindingMismatch("trace"));
    }
    let is_over_limit = ledger.slots.len() > MAX_REPLAY_OBSERVATIONS
        || ledger.observations.len() > MAX_REPLAY_OBSERVATIONS
        || ledger.reached_sources.len() > MAX_REPLAY_SOURCES
        || boundary.opaque_diagnostics.len() > MAX_REPLAY_OPAQUE_DIAGNOSTICS;
    if is_over_limit {
        blockers.push(PlaybackEdgeBlocker::LimitExceeded("ledger"));
    }
    match identify_playback_sighting_ledger(ledger) {
        Ok(identity) if identity == ledger.ledger_ref => {}
        Ok(_) | Err(_) => blockers.push(PlaybackEdgeBlocker::LedgerIdentityMismatch),
    }
    blockers
}

fn source_reach_blockers(
    inventory: &PlaybackSourceManifest,
    ledger: &PlaybackSightingLedger,
    trace: &PlaybackTransitionTrail,
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    for source_id in &ledger.reached_sources {
        match inventory.source(source_id) {
            None => blockers.push(PlaybackEdgeBlocker::UnknownSource(source_id.clone())),
            Some(source) if source.handling == PlaybackSourceHandling::Unsupported => {
                blockers.push(PlaybackEdgeBlocker::UnsupportedSource(source_id.clone()));
            }
            Some(_) => {}
        }
    }
    let reached = ledger.reached_sources.iter().map(String::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let steps = trace.steps.iter().map(|step| step.position).collect::<alloc::collections::BTreeSet<_>>();
    for slot in &ledger.slots {
        match inventory.source(&slot.source_id) {
            None => blockers.push(PlaybackEdgeBlocker::UnknownSource(slot.source_id.clone())),
            Some(source) if source.handling != PlaybackSourceHandling::RecordedObservation => {
                blockers.push(PlaybackEdgeBlocker::UnrecordedHandling(slot.source_id.clone()));
            }
            Some(_) => {}
        }
        if !reached.contains(slot.source_id.as_str()) {
            blockers.push(PlaybackEdgeBlocker::UnknownSource(slot.source_id.clone()));
        }
        if !steps.contains(&slot.step_position) {
            blockers.push(PlaybackEdgeBlocker::StepOutsideTrace(slot.step_position));
        }
    }
    blockers
}

fn observation_blockers(
    inventory: &PlaybackSourceManifest,
    ledger: &PlaybackSightingLedger,
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    if let Some((step_position, logical_position)) =
        first_order_violation(ledger.slots.iter().map(PlaybackSightingSlot::order_key))
    {
        blockers.push(PlaybackEdgeBlocker::OrderingDivergence {
            step_position,
            logical_position,
        });
    }
    let mut recorded = alloc::collections::BTreeMap::new();
    for observation in &ledger.observations {
        let key = observation.slot.order_key();
        if recorded.insert(key, observation).is_some() {
            blockers.push(PlaybackEdgeBlocker::DuplicateObservation {
                step_position: key.0,
                logical_position: key.1,
            });
        }
        blockers.extend(sealing_blockers(inventory, observation));
    }
    if let Some((step_position, logical_position)) =
        first_order_violation(ledger.observations.iter().map(|observation| observation.slot.order_key()))
        && !recorded.is_empty()
    {
        blockers.push(PlaybackEdgeBlocker::OrderingDivergence {
            step_position,
            logical_position,
        });
    }
    let slots = ledger
        .slots
        .iter()
        .map(PlaybackSightingSlot::order_key)
        .collect::<alloc::collections::BTreeSet<_>>();
    for (step_position, logical_position) in slots.iter().filter(|key| !recorded.contains_key(*key)) {
        blockers.push(PlaybackEdgeBlocker::MissingObservation {
            step_position: *step_position,
            logical_position: *logical_position,
        });
    }
    for (step_position, logical_position) in recorded.keys().filter(|key| !slots.contains(*key)) {
        blockers.push(PlaybackEdgeBlocker::ExtraObservation {
            step_position: *step_position,
            logical_position: *logical_position,
        });
    }
    blockers.extend(first_slot_divergence(&ledger.slots, &ledger.observations));
    blockers
}

/// Identity, cohort, protection, and secrecy of one recorded observation.
fn sealing_blockers(
    inventory: &PlaybackSourceManifest,
    observation: &RecordedPlaybackSighting,
) -> Vec<PlaybackEdgeBlocker> {
    let reference = observation.observation_ref.clone();
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    match identify_recorded_playback_sighting(observation) {
        Ok(identity) if identity == observation.observation_ref => {}
        Ok(_) | Err(_) => blockers.push(PlaybackEdgeBlocker::ObservationIdentityMismatch(reference.clone())),
    }
    if observation.adapter_cohort_ref != inventory.adapter_cohort_ref {
        blockers.push(PlaybackEdgeBlocker::AdapterDrift(reference.clone()));
    }
    if observation.protection_profile_ref != inventory.protection_profile_ref {
        blockers.push(PlaybackEdgeBlocker::ProtectionDrift(reference.clone()));
    }
    let is_sensitive = inventory.source(&observation.slot.source_id).is_some_and(|source| source.is_sensitive);
    if is_sensitive && observation.protection == PlaybackMemberProtection::Public {
        blockers.push(PlaybackEdgeBlocker::PlaintextSecret(reference.clone()));
    }
    let is_well_formed = match &observation.outcome {
        PlaybackSightingOutcome::Result {
            result_ref,
            length_bytes,
        } => valid_reference(result_ref) && *length_bytes <= MAX_REPLAY_OBSERVATION_BYTES,
        PlaybackSightingOutcome::Error { error_class } => valid_edge_text(error_class),
    };
    let is_slot_well_formed =
        valid_edge_text(&observation.slot.operation_id) && valid_reference(&observation.slot.request_ref);
    if !is_well_formed || !is_slot_well_formed {
        blockers.push(PlaybackEdgeBlocker::MalformedObservation(reference));
    }
    blockers
}

/// An opaque diagnostic stays detached: it binds the one admitted cohort,
/// claims only detached diagnostics, and never counts toward a slot.
// r[impl molten.world_replay_boundary.opaque_native]
fn opaque_blockers(
    inventory: &PlaybackSourceManifest,
    diagnostics: &[OpaquePlaybackDiagnostic],
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    for diagnostic in diagnostics {
        let reference = diagnostic.descriptor_ref.clone();
        if inventory.opaque_diagnostic_cohort_ref.as_deref() != Some(diagnostic.cohort_ref.as_str()) {
            blockers.push(PlaybackEdgeBlocker::OpaqueCohortMismatch(reference.clone()));
        }
        if diagnostic.claims != [OpaqueDiagnosticClaim::DetachedDiagnostic] {
            blockers.push(PlaybackEdgeBlocker::OpaqueOverclaim(reference.clone()));
        }
        if !valid_reference(&diagnostic.descriptor_ref) {
            blockers.push(PlaybackEdgeBlocker::InvalidRecord("opaque-descriptor-ref"));
        }
        if let Some(native) = &diagnostic.native_process {
            blockers.extend(native_process_blockers(diagnostic, native));
        }
    }
    blockers
}

/// A native-process binding stays exact and detached: it must name the same
/// descriptor and cohort, declare a current replay class, stay within record
/// and non-claim bounds, and keep every text field bounded. It never satisfies
/// a slot or changes a semantic decision.
// r[impl molten.world_replay_boundary.opaque_native]
fn native_process_blockers(
    diagnostic: &OpaquePlaybackDiagnostic,
    native: &NativeProcessDiagnostic,
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(4);
    let reference = diagnostic.descriptor_ref.clone();
    if native.descriptor_ref != diagnostic.descriptor_ref || !valid_reference(&native.descriptor_ref) {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-descriptor"));
    }
    if !valid_reference(&native.profile_ref) {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-profile"));
    }
    if native.producer_cohort != diagnostic.cohort_ref {
        blockers.push(PlaybackEdgeBlocker::OpaqueCohortMismatch(reference.clone()));
    }
    if native.record_count == 0 || native.record_count > MAX_NATIVE_PROCESS_RECORDS {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-records"));
    }
    if native.non_claims.is_empty()
        || native.non_claims.len() > MAX_NATIVE_PROCESS_NON_CLAIMS
        || native
            .non_claims
            .iter()
            .any(|claim| claim.is_empty() || claim.len() > MAX_NATIVE_PROCESS_TEXT_BYTES)
    {
        blockers.push(PlaybackEdgeBlocker::OpaqueOverclaim(reference.clone()));
    }
    blockers
}

fn bounded_count(count: usize) -> Result<u32, Vec<PlaybackEdgeBlocker>> {
    u32::try_from(count).map_err(|_| vec![PlaybackEdgeBlocker::LimitExceeded("count")])
}

fn admission(boundary: &PlaybackSightingEdge) -> Result<PlaybackObservationAdmission, Vec<PlaybackEdgeBlocker>> {
    let inventory = &boundary.inventory;
    let count = |handling| bounded_count(inventory.sources.iter().filter(|source| source.handling == handling).count());
    let sealed_effect_refs = boundary
        .ledger
        .observations
        .iter()
        .filter(|observation| {
            inventory.source(&observation.slot.source_id).is_some_and(|source| source.is_external_mutation)
        })
        .map(|observation| observation.observation_ref.clone())
        .collect();
    Ok(PlaybackObservationAdmission {
        inventory_ref: inventory.inventory_ref.clone(),
        ledger_ref: boundary.ledger.ledger_ref.clone(),
        horizon: boundary.ledger.slots.last().map(PlaybackSightingSlot::order_key),
        sealed_effect_refs,
        recorded_observations: bounded_count(boundary.ledger.observations.len())?,
        deterministic_sources: count(PlaybackSourceHandling::Deterministic)?,
        simulated_sources: count(PlaybackSourceHandling::Simulated)?,
        recorded_sources: count(PlaybackSourceHandling::RecordedObservation)?,
        opaque_diagnostic_refs: boundary
            .opaque_diagnostics
            .iter()
            .map(|diagnostic| diagnostic.descriptor_ref.clone())
            .collect(),
    })
}

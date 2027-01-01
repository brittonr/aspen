use super::super::tests::fixture::*;
use super::super::tests::sealed::*;
use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod admission;
mod evidence;
mod native;

fn admit(request: &PlaybackBlueprintRequest) -> Result<PlaybackObservationAdmission, Vec<PlaybackEdgeBlocker>> {
    admit_playback_observations(&request.boundary, &request.trace)
}

fn blockers(request: &PlaybackBlueprintRequest) -> Vec<PlaybackEdgeBlocker> {
    admit(request).expect_err("the boundary is blocked")
}

/// Apply `change` to the ledger, then re-identify it, so only the changed
/// fact can block.
fn with_ledger(request: &mut PlaybackBlueprintRequest, change: impl FnOnce(&mut PlaybackSightingLedger)) {
    change(&mut request.boundary.ledger);
    request.boundary.ledger = reidentify_ledger(request.boundary.ledger.clone());
}

/// Apply `change` to the inventory, then re-identify it and rebind the ledger.
fn with_inventory(request: &mut PlaybackBlueprintRequest, change: impl FnOnce(&mut PlaybackSourceManifest)) {
    change(&mut request.boundary.inventory);
    request.boundary.inventory = reidentify_inventory(request.boundary.inventory.clone());
    let inventory_ref = request.boundary.inventory.inventory_ref.clone();
    with_ledger(request, |ledger| ledger.inventory_ref = inventory_ref);
}

fn first_step(request: &PlaybackBlueprintRequest) -> u64 {
    request.trace.steps[0].position
}

fn second_step(request: &PlaybackBlueprintRequest) -> u64 {
    request.trace.steps[1].position
}

#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world promotion CLI composes explicit request documents and capability-backed readback"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "operator commands retain the public world promotion protocol spelling"
    )
)]

use std::path::Path;
use std::path::PathBuf;

use molten::failures::Failure;
use molten::failures::Result;
use molten::world_promotion::LocalPromotionReceipts;
use molten::world_promotion::LocalWorldPromotionStore;
use molten::world_promotion::WorldPromotionBookkeepingPort;
use molten::world_promotion::canonical_promotion_plan;
use molten::world_promotion::recover_interrupted_attempts;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_head::WorldBranchClass;
use molten_core::world_head::WorldBranchId;
use molten_core::world_head::WorldHeadPolicyRef;
use molten_core::world_promotion::*;
use molten_node_host::node_state::DirectoryRoot;
use molten_node_host::node_state::NamespaceKind;
use serde::Deserialize;

#[path = "worldpromotion/execute.rs"]
mod execute;
#[path = "worldpromotion/material.rs"]
mod material;
#[path = "worldpromotion/mutations.rs"]
mod mutations;
#[path = "worldpromotion/retry.rs"]
mod retry;

#[derive(Debug, clap::Subcommand)]
pub(crate) enum WorldPromotionCommand {
    Plan {
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Promote {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        authority: PathBuf,
        #[arg(long)]
        closure: PathBuf,
        #[arg(long)]
        trusted_signer: String,
    },
    PublishIntent {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        intent: PathBuf,
    },
    OutboxInspect {
        #[arg(long)]
        state_root: PathBuf,
    },
    RetryPlan {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        authority: PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        reservation_ref: String,
        #[arg(long)]
        attempt_ref: String,
        #[arg(long)]
        next_attempt_ref: String,
        #[arg(long)]
        acknowledge_duplicate_risk: bool,
    },
    Reconcile {
        #[arg(long)]
        state_root: PathBuf,
    },
    Deny {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        reservation_ref: String,
        #[arg(long)]
        authority: PathBuf,
        #[arg(long)]
        trusted_signer: String,
    },
    Abandon {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        authority: PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        attempt_ref: String,
        #[arg(long)]
        acknowledge_unknown_outcome: bool,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PromotionDocument {
    operation_ref: String,
    branch_id: String,
    expected_head: String,
    candidate_head: String,
    expected_generation: u64,
    policy_ref: String,
    authority_ref: String,
    authority_admitted: bool,
    intent_closure_complete: bool,
    simulation_only: bool,
    intents: Vec<material::IntentDocument>,
}

pub(crate) fn run_world_promotion_command(command: WorldPromotionCommand) -> Result<()> {
    match command {
        WorldPromotionCommand::Plan { request, out } => plan(&request, &out),
        WorldPromotionCommand::Promote {
            state_root,
            request,
            authority,
            closure,
            trusted_signer,
        } => execute::promote(&state_root, &request, &authority, &closure, &trusted_signer),
        WorldPromotionCommand::OutboxInspect { state_root } => inspect_outbox(&state_root),
        WorldPromotionCommand::PublishIntent { state_root, intent } => material::publish_intent(&state_root, &intent),
        WorldPromotionCommand::RetryPlan {
            state_root,
            request,
            authority,
            trusted_signer,
            reservation_ref,
            attempt_ref,
            next_attempt_ref,
            acknowledge_duplicate_risk,
        } => retry::retry_plan(retry::RetryPlanArguments {
            state_root: &state_root,
            request_path: &request,
            authority: &authority,
            trusted_signer: &trusted_signer,
            reservation_ref: &reservation_ref,
            attempt_ref: &attempt_ref,
            next_attempt_ref: &next_attempt_ref,
            is_acknowledged: acknowledge_duplicate_risk,
        }),
        WorldPromotionCommand::Reconcile { state_root } => reconcile(&state_root),
        WorldPromotionCommand::Deny {
            state_root,
            request,
            reservation_ref,
            authority,
            trusted_signer,
        } => mutations::deny(mutations::DenyArguments {
            state_root: &state_root,
            request_path: &request,
            reservation_ref: &reservation_ref,
            authority: &authority,
            trusted_signer: &trusted_signer,
        }),
        WorldPromotionCommand::Abandon {
            state_root,
            request,
            authority,
            trusted_signer,
            attempt_ref,
            acknowledge_unknown_outcome,
        } => {
            if !acknowledge_unknown_outcome {
                return Err(Failure::invalid_harness("abandon requires explicit unknown-outcome acknowledgement"));
            }
            mutations::abandon(mutations::AbandonArguments {
                state_root: &state_root,
                request_path: &request,
                authority: &authority,
                trusted_signer: &trusted_signer,
                attempt_ref: &attempt_ref,
                is_unknown_outcome_acknowledged: acknowledge_unknown_outcome,
            })
        }
    }
}

fn plan(request_path: &Path, out: &Path) -> Result<()> {
    let request = read_request(request_path)?;
    let plan = plan_world_promotion(&request)
        .map_err(|issues| Failure::invalid_harness(format!("world promotion planning denied: {issues:?}")))?;
    let canonical = canonical_promotion_plan(&plan)?;
    std::fs::write(out, &canonical.bytes)?;
    println!("plan_ref={}", plan.plan_ref);
    println!("candidate_head={}", plan.after.head);
    println!("reservation_count={}", plan.reservations.len());
    println!("external_effects_completed=false");
    println!("plan_out={}", out.display());
    Ok(())
}

fn inspect_outbox(state_root: &Path) -> Result<()> {
    let store = open_store(state_root)?;
    let reservations = store.list_reservations()?;
    println!("reservation_count={}", reservations.len());
    for reservation in reservations {
        println!("reservation.{}={}", reservation.state.as_str(), reservation.reservation_ref);
    }
    println!("dispatch_authorized=false");
    Ok(())
}

fn reconcile(state_root: &Path) -> Result<()> {
    let mut store = open_store(state_root)?;
    // This process holds the store, so an attempt still marked attempting was interrupted.
    let mut receipts = LocalPromotionReceipts::open(state_root)?;
    let recovered = recover_interrupted_attempts(&mut store, &mut receipts)?;
    let reservations = store.list_reservations()?;
    let unresolved = reservations
        .iter()
        .filter(|reservation| {
            matches!(
                reservation.state,
                WorldReleaseState::Uncertain | WorldReleaseState::Conflict | WorldReleaseState::Attempting
            )
        })
        .count();
    println!("recovered_interrupted_attempts={}", recovered.len());
    for attempt in &recovered {
        println!("recovered_attempt={}", attempt.attempt_ref);
    }
    println!("reservation_count={}", reservations.len());
    println!("unresolved_count={unresolved}");
    println!("observation_first=true");
    println!("automatic_retry=false");
    Ok(())
}

pub(super) fn read_request(path: &Path) -> Result<WorldPromotionRequest> {
    let document: PromotionDocument = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|error| Failure::invalid_harness(format!("parse promotion request: {error}")))?;
    let policy_ref = WorldHeadPolicyRef::new(document.policy_ref).map_err(head_reference_error)?;
    Ok(WorldPromotionRequest {
        operation_ref: WorldPromotionOperationRef::new(document.operation_ref).map_err(reference_error)?,
        branch_id: WorldBranchId::new(document.branch_id).map_err(head_reference_error)?,
        branch_class: WorldBranchClass::Candidate,
        expected_head: WorldCommitRef::new(document.expected_head).map_err(commit_reference_error)?,
        candidate_head: WorldCommitRef::new(document.candidate_head).map_err(commit_reference_error)?,
        expected_generation: document.expected_generation,
        policy_ref: policy_ref.clone(),
        authority: WorldPromotionAuthorityObservation {
            authority_ref: WorldPromotionAuthorityRef::new(document.authority_ref).map_err(reference_error)?,
            policy_ref,
            observed_generation: document.expected_generation,
            admitted: document.authority_admitted,
        },
        intent_closure_complete: document.intent_closure_complete,
        simulation_only: document.simulation_only,
        intents: document.intents.into_iter().map(material::parse_intent).collect::<Result<Vec<_>>>()?,
        bounds: WorldPromotionBounds::standard(),
    })
}

/// The admitted live wall clock's Unix seconds, against which signed grant expiry is decided.
pub(super) fn observed_unix_seconds() -> Result<u64> {
    molten::world_witness::WallClock::unix_seconds(&mut molten::world_witness::live_clock()?)
}

pub(super) fn open_store(state_root: &Path) -> Result<LocalWorldPromotionStore> {
    let root = DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(NamespaceKind::Storage)?;
    LocalWorldPromotionStore::open(&storage)
}

pub(super) fn reference_error(error: WorldPromotionReferenceError) -> Failure {
    Failure::invalid_harness(format!("invalid world promotion reference: {error:?}"))
}

fn head_reference_error(error: molten_core::world_head::WorldHeadReferenceError) -> Failure {
    Failure::invalid_harness(format!("invalid world head reference: {error}"))
}

fn commit_reference_error(error: molten_core::world_commit::WorldCommitReferenceError) -> Failure {
    Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}

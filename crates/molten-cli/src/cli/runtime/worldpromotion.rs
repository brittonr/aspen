use molten_core::world_promotion::*;
use serde::Deserialize;

#[path = "worldpromotion/execute.rs"]
mod execute;
#[path = "worldpromotion/material.rs"]
mod material;
#[path = "worldpromotion/mutations.rs"]
mod mutations;
#[path = "worldpromotion/ops.rs"]
mod ops;
#[path = "worldpromotion/retry.rs"]
mod retry;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum WorldPromotionCommand {
    Plan {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    Promote {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        authority: std::path::PathBuf,
        #[arg(long)]
        closure: std::path::PathBuf,
        #[arg(long)]
        trusted_signer: String,
    },
    PublishIntent {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        intent: std::path::PathBuf,
    },
    OutboxInspect {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    RetryPlan {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        authority: std::path::PathBuf,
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
        state_root: std::path::PathBuf,
    },
    Deny {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        reservation_ref: String,
        #[arg(long)]
        authority: std::path::PathBuf,
        #[arg(long)]
        trusted_signer: String,
    },
    Abandon {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        authority: std::path::PathBuf,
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

pub(crate) fn run_world_promotion_command(command: WorldPromotionCommand) -> molten::failures::Result<()> {
    match command {
        WorldPromotionCommand::Plan { request, out } => ops::plan(&request, &out),
        WorldPromotionCommand::Promote {
            state_root,
            request,
            authority,
            closure,
            trusted_signer,
        } => execute::promote(&state_root, &request, &authority, &closure, &trusted_signer),
        WorldPromotionCommand::OutboxInspect { state_root } => ops::inspect_outbox(&state_root),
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
        } => retry::execute_plan(retry::PlanArguments {
            state_root: &state_root,
            request_path: &request,
            authority: &authority,
            trusted_signer: &trusted_signer,
            reservation_ref: &reservation_ref,
            attempt_ref: &attempt_ref,
            next_attempt_ref: &next_attempt_ref,
            is_acknowledged: acknowledge_duplicate_risk,
        }),
        WorldPromotionCommand::Reconcile { state_root } => ops::reconcile(&state_root),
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
                return Err(molten::failures::Failure::invalid_harness(
                    "abandon requires explicit unknown-outcome acknowledgement",
                ));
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

pub(super) fn read_request(path: &std::path::Path) -> molten::failures::Result<RolloutRequest> {
    let document: PromotionDocument = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("parse promotion request: {error}")))?;
    let policy_ref =
        molten_core::world_head::WorldHeadPolicyRef::new(document.policy_ref).map_err(head_reference_error)?;
    let request = RolloutRequest {
        operation_ref: WorldPromotionOperationRef::new(document.operation_ref).map_err(reference_error)?,
        branch_id: molten_core::world_head::TipBranchId::new(document.branch_id).map_err(head_reference_error)?,
        branch_class: molten_core::world_head::TipBranchClass::Candidate,
        expected_head: molten_core::world_commit::WorldCommitRef::new(document.expected_head)
            .map_err(commit_reference_error)?,
        candidate_head: molten_core::world_commit::WorldCommitRef::new(document.candidate_head)
            .map_err(commit_reference_error)?,
        expected_generation: document.expected_generation,
        policy_ref: policy_ref.clone(),
        authority: RolloutAuthorityObservation {
            authority_ref: WorldPromotionAuthorityRef::new(document.authority_ref).map_err(reference_error)?,
            policy_ref,
            observed_generation: document.expected_generation,
            admitted: document.authority_admitted,
        },
        intent_closure_complete: document.intent_closure_complete,
        simulation_only: document.simulation_only,
        intents: document
            .intents
            .into_iter()
            .map(material::parse_intent)
            .collect::<molten::failures::Result<Vec<_>>>()?,
        bounds: RolloutBounds::standard(),
    };
    debug_assert_eq!(request.policy_ref, request.authority.policy_ref, "request and authority policy_ref must match");
    debug_assert_eq!(
        request.expected_generation, request.authority.observed_generation,
        "expected and observed generation must match"
    );
    Ok(request)
}

/// The admitted live wall clock's Unix seconds, against which signed grant expiry is decided.
pub(super) fn observed_unix_seconds() -> molten::failures::Result<u64> {
    molten::world_witness::WallClock::unix_seconds(&mut molten::world_witness::live_clock()?)
}

pub(super) fn open_store(
    state_root: &std::path::Path,
) -> molten::failures::Result<molten::world_promotion::LocalRolloutLedger> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    molten::world_promotion::LocalRolloutLedger::open(&storage)
}

pub(super) fn reference_error(error: RolloutPointerError) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("invalid world promotion reference: {error:?}"))
}

fn head_reference_error(error: molten_core::world_head::TipPointerError) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("invalid world head reference: {error}"))
}

fn commit_reference_error(error: molten_core::world_commit::RevisionPointerError) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}

use molten_core::world_commit::SnapshotProfileRef;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_head::*;
use molten_core::world_promotion::*;
use molten_node_host::error::Result;
use molten_node_host::node_state::DirectoryRoot;
use molten_node_host::node_state::NamespaceKind;
use molten_node_host::node_state::Scope;
use molten_world_head::LocalWorldHeadStore;
use molten_world_head::WorldHeadFreshAdmission;
use molten_world_head::WorldHeadMutationOutcome;
use molten_world_head::WorldHeadStatePort;
use molten_world_head::WorldHeadTransitionReceiptInput;
use molten_world_head::canonical_world_head_transition_receipt;
use molten_world_promotion::CanonicalWorldPromotionRecord;
use molten_world_promotion::LocalWorldPromotionStore;
use molten_world_promotion::WorldDispatchPorts;
use molten_world_promotion::WorldEffectAdmissionPort;
use molten_world_promotion::WorldEffectDispatcherPort;
use molten_world_promotion::WorldPromotionCurrentPort;
use molten_world_promotion::WorldPromotionPorts;
use molten_world_promotion::WorldPromotionReceiptPort;
use molten_world_promotion::dispatch_world_reservation;
use molten_world_promotion::promote_world;

use super::*;

const CURRENT_GENERATION: u64 = 1;
const OBSERVED_UNIX_SECONDS: u64 = 1_000;
const GRANT_EXPIRES_AT: u64 = 2_000;
const PROMOTION_EFFECT_SEQUENCE: u64 = 0;
const OBSERVATION_BYTES: u64 = 64;

fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn intent(label: &str, class: WorldIntentReleaseClass) -> WorldEffectIntent {
    WorldEffectIntent {
        intent_ref: WorldEffectIntentRef::new(reference(&format!("intent:{label}"))).expect("intent ref"),
        semantic_ref: WorldSemanticIntentRef::new(reference(&format!("semantic:{label}"))).expect("semantic ref"),
        handler_ref: WorldPromotionHandlerRef::new(reference(&format!("handler:{label}"))).expect("handler ref"),
        adapter_ref: WorldPromotionAdapterRef::new(reference(&format!("adapter:{label}"))).expect("adapter ref"),
        release_class: Some(class),
    }
}

fn promotion_request() -> WorldPromotionRequest {
    let policy_ref = WorldHeadPolicyRef::new(reference("promotion-policy")).expect("policy ref");
    WorldPromotionRequest {
        operation_ref: WorldPromotionOperationRef::new(reference("promotion-operation")).expect("operation ref"),
        branch_id: WorldBranchId::new("release").expect("branch"),
        branch_class: WorldBranchClass::Candidate,
        expected_head: WorldCommitRef::new(reference("active")).expect("active commit"),
        candidate_head: WorldCommitRef::new(reference("candidate")).expect("candidate commit"),
        expected_generation: CURRENT_GENERATION,
        policy_ref: policy_ref.clone(),
        authority: WorldPromotionAuthorityObservation {
            authority_ref: WorldPromotionAuthorityRef::new(reference("promotion-authority")).expect("authority ref"),
            policy_ref,
            observed_generation: CURRENT_GENERATION,
            admitted: true,
        },
        intent_closure_complete: true,
        simulation_only: false,
        intents: vec![
            intent("release", WorldIntentReleaseClass::Release),
            intent("retain", WorldIntentReleaseClass::Retain),
        ],
        bounds: WorldPromotionBounds::standard(),
    }
}

fn seed_head(storage: &Scope, request: &WorldPromotionRequest) {
    let mut head_store = LocalWorldHeadStore::open(storage).expect("head store");
    let state = WorldHeadState {
        branch_id: request.branch_id.clone(),
        branch_class: request.branch_class,
        head: request.expected_head.clone(),
        generation: request.expected_generation,
        policy_ref: request.policy_ref.clone(),
    };
    let claim_ref = WorldHeadClaimRef::new(reference("seed-claim")).expect("claim ref");
    let plan = WorldHeadTransitionPlan {
        claim_ref: claim_ref.clone(),
        before: None,
        after: state,
        choregraph_before_identity: None,
        choregraph_after_identity: reference("seed-choregraph"),
        currentness: WorldHeadCurrentnessClass::RelativeToObservedStore,
    };
    let statement_ref = WorldHeadStatementRef::new(reference("seed-statement")).expect("statement ref");
    let receipt = canonical_world_head_transition_receipt(&WorldHeadTransitionReceiptInput {
        decision: "admitted",
        plan: Some(&plan),
        claim_ref: &claim_ref,
        statement_ref: &statement_ref,
        authentication_decision_ref: &reference("seed-authentication"),
        authority_ref: &reference("seed-authority"),
        issue_codes: &[],
    })
    .expect("seed receipt");
    let outcome = head_store
        .apply_transition(&plan, &receipt, |_observed| {
            Ok(WorldHeadFreshAdmission {
                authentication_passed: true,
                authority: WorldHeadAuthorityObservation {
                    authority_ref: WorldHeadAuthorityRef::new(reference("seed-authority")).expect("authority ref"),
                    policy_ref: request.policy_ref.clone(),
                    admitted: true,
                    observed_generation: 0,
                },
            })
        })
        .expect("seed head");
    assert_eq!(outcome, WorldHeadMutationOutcome::Applied);
}

fn expected_initial_attempt(reservation: &WorldReleaseReservation) -> WorldReleaseAttemptRef {
    let mut hasher = blake3::Hasher::new_derive_key("onixresearch.molten.world-promotion.transaction-attempt.v1");
    for field in [reservation.reservation_ref.as_str(), reservation.operation_ref.as_str()] {
        let length = u64::try_from(field.len()).expect("field length");
        hasher.update(&length.to_be_bytes());
        hasher.update(field.as_bytes());
    }
    WorldReleaseAttemptRef::new(format!("blake3:{}", hasher.finalize().to_hex())).expect("attempt ref")
}

struct AdmittedCurrent;

impl WorldPromotionCurrentPort for AdmittedCurrent {
    fn observe_transaction(&mut self, plan: &WorldPromotionPlan) -> Result<WorldPromotionTransactionFacts> {
        Ok(WorldPromotionTransactionFacts {
            grant: WorldPromotionGrant {
                branch_id: plan.before.branch_id.clone(),
                authority_ref: plan.authority_ref.clone(),
                policy_ref: plan.after.policy_ref.clone(),
                generation: plan.before.generation,
                admitted: true,
                target: WorldPromotionGrantTarget::Promote {
                    candidate_head: plan.after.head.clone(),
                },
                nonce: WorldPromotionGrantNonce::new(
                    blake3::hash(plan.operation_ref.as_str().as_bytes()).to_hex().to_string(),
                )
                .expect("grant nonce"),
                expires_at: GRANT_EXPIRES_AT,
            },
            observed_unix_seconds: OBSERVED_UNIX_SECONDS,
            intent_closure_complete: true,
            intent_material_available: true,
            reservation_refs: plan.reservations.iter().map(|reservation| reservation.reservation_ref.clone()).collect(),
        })
    }
}

struct AdmittedDispatch;

impl WorldEffectAdmissionPort for AdmittedDispatch {
    fn observe_dispatch(
        &mut self,
        _plan: &WorldPromotionPlan,
        _reservation: &WorldReleaseReservation,
    ) -> Result<WorldDispatchFacts> {
        Ok(WorldDispatchFacts {
            observed_generation: CURRENT_GENERATION + 1,
            authority_admitted: true,
            policy_admitted: true,
            capability_admitted: true,
            handler_matches: true,
            adapter_matches: true,
        })
    }
}

struct FixedDispatcher(WorldAttemptObservation);

impl WorldEffectDispatcherPort for FixedDispatcher {
    fn dispatch(&mut self, _plan: &WorldDispatchPlan) -> Result<WorldAttemptObservation> {
        Ok(self.0.clone())
    }
}

struct NoopReceipts;

impl WorldPromotionReceiptPort for NoopReceipts {
    fn publish_promotion_receipt(&mut self, _receipt: &CanonicalWorldPromotionRecord) -> Result<()> {
        Ok(())
    }
}

// r[verify molten.world_promotion.observation_commit]
// r[verify molten.world_promotion.verification]
#[test]
fn effect_log_parity_binds_acknowledged_observation_to_follow_up_commit() {
    let request = promotion_request();
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
    let root = DirectoryRoot::from_dir(temporary.try_clone().expect("clone temporary root"));
    root.create_layout().expect("state layout");
    let storage = root.namespace(NamespaceKind::Storage).expect("storage namespace");
    seed_head(&storage, &request);
    let mut store = LocalWorldPromotionStore::open(&storage).expect("promotion store");

    let mut current = AdmittedCurrent;
    let mut promotion_receipts = NoopReceipts;
    let promoted = promote_world(&request, WorldPromotionPorts {
        current: &mut current,
        transaction: &mut store,
        receipts: &mut promotion_receipts,
    })
    .expect("promotion");
    let reservation = promoted.committed_reservations[0].clone();
    let attempt_ref = expected_initial_attempt(&reservation);
    let observation_ref =
        WorldReleaseObservationRef::new(reference("effect-log-observation")).expect("observation ref");
    let mut admission = AdmittedDispatch;
    let mut dispatcher = FixedDispatcher(WorldAttemptObservation::Succeeded(observation_ref.clone()));
    let mut dispatch_receipts = NoopReceipts;
    let dispatched =
        dispatch_world_reservation(&promoted.plan, &reservation.reservation_ref, &attempt_ref, WorldDispatchPorts {
            transaction: &mut store,
            admission: &mut admission,
            dispatcher: &mut dispatcher,
            receipts: &mut dispatch_receipts,
        })
        .expect("dispatch");
    let acknowledged =
        acknowledge_attempt(dispatched.attempt.as_ref().expect("attempt")).expect("acknowledged attempt");

    assert_effect_log_parity(promoted.plan.plan_ref.as_str(), &reservation, &acknowledged, &observation_ref);

    let follow_up = plan_world_promotion_observation_commit(&WorldPromotionObservationCommitRequest {
        reservation,
        attempt: acknowledged,
        successor_commit: WorldCommitRef::new(reference("observation-successor")).expect("successor"),
        logical_profile_ref: SnapshotProfileRef::new(reference("logical-world-profile")).expect("profile"),
        observation_schema_ref: reference("world-release-observation-schema"),
        observation_byte_length: OBSERVATION_BYTES,
    })
    .expect("follow-up observation commit");
    assert_eq!(follow_up.trace.steps[0].input.input_ref, observation_ref.as_str());
    assert!(!follow_up.mutates_promoted_commit);
    assert!(!follow_up.grants_dispatch_authority);
}

/// The effect log entry for the acknowledged release attempt validates against the consumed effect.
fn assert_effect_log_parity(
    plan_ref: &str,
    reservation: &WorldReleaseReservation,
    acknowledged: &WorldAttemptRecord,
    observation_ref: &WorldReleaseObservationRef,
) {
    let entry = EffectLogEntry {
        sequence: PROMOTION_EFFECT_SEQUENCE,
        effect_kind: "world-release".to_string(),
        run_identity_ref: plan_ref.to_string(),
        handler_profile_ref: reservation.handler_ref.as_str().to_string(),
        turn_ref: acknowledged.attempt_ref.as_str().to_string(),
        boundary_ref: reservation.reservation_ref.as_str().to_string(),
        request_ref: reservation.intent_ref.as_str().to_string(),
        response_ref: observation_ref.as_str().to_string(),
    };
    let consumed = ConsumedEffect {
        sequence: PROMOTION_EFFECT_SEQUENCE,
        effect_kind: entry.effect_kind.clone(),
        request_ref: entry.request_ref.clone(),
        response_ref: entry.response_ref.clone(),
        boundary_ref: entry.boundary_ref.clone(),
        used_live_fallback: false,
    };
    let validation = validate_effect_log(EffectLogValidationInput {
        expected_run_identity_ref: &entry.run_identity_ref,
        expected_handler_profile_ref: &entry.handler_profile_ref,
        entries: std::slice::from_ref(&entry),
        consumed: std::slice::from_ref(&consumed),
    })
    .expect("effect log validation");
    assert_eq!(validation.decision, "pass");
}

// r[verify molten.world_promotion.verification]
#[test]
fn promotion_effect_log_rejects_missing_mismatched_and_live_fallback_outcomes() {
    let run_ref = reference("promotion-run");
    let handler_ref = reference("promotion-handler");
    let request_ref = reference("promotion-request");
    let response_ref = reference("promotion-response");
    let boundary_ref = reference("promotion-boundary");
    let entry = EffectLogEntry {
        sequence: PROMOTION_EFFECT_SEQUENCE,
        effect_kind: "world-release".to_string(),
        run_identity_ref: run_ref.clone(),
        handler_profile_ref: handler_ref.clone(),
        turn_ref: reference("promotion-turn"),
        boundary_ref: boundary_ref.clone(),
        request_ref: request_ref.clone(),
        response_ref: response_ref.clone(),
    };
    let consumed = ConsumedEffect {
        sequence: PROMOTION_EFFECT_SEQUENCE,
        effect_kind: entry.effect_kind.clone(),
        request_ref,
        response_ref: response_ref.clone(),
        boundary_ref,
        used_live_fallback: false,
    };

    let missing = validate_effect_log(EffectLogValidationInput {
        expected_run_identity_ref: &run_ref,
        expected_handler_profile_ref: &handler_ref,
        entries: &[],
        consumed: std::slice::from_ref(&consumed),
    })
    .expect("missing validation");
    assert_eq!(missing.decision, "deny");

    let mut mismatched = consumed.clone();
    mismatched.response_ref = reference("other-response");
    let mismatch = validate_effect_log(EffectLogValidationInput {
        expected_run_identity_ref: &run_ref,
        expected_handler_profile_ref: &handler_ref,
        entries: std::slice::from_ref(&entry),
        consumed: std::slice::from_ref(&mismatched),
    })
    .expect("mismatch validation");
    assert_eq!(mismatch.decision, "deny");

    let mut live = consumed;
    live.used_live_fallback = true;
    let fallback = validate_effect_log(EffectLogValidationInput {
        expected_run_identity_ref: &run_ref,
        expected_handler_profile_ref: &handler_ref,
        entries: std::slice::from_ref(&entry),
        consumed: std::slice::from_ref(&live),
    })
    .expect("fallback validation");
    assert_eq!(fallback.decision, "deny");
}

use molten_core::world_head::*;
use molten_core::world_promotion::*;
use molten_world_head::WorldHeadStatePort;
use molten_world_promotion::WorldEffectAdmissionPort;
use molten_world_promotion::WorldEffectDispatcherPort;
use molten_world_promotion::WorldPromotionCurrentPort;
use molten_world_promotion::WorldPromotionReceiptPort;

pub(super) const CURRENT_GENERATION: u64 = 1;
pub(super) const OBSERVED_UNIX_SECONDS: u64 = 1_000;
pub(super) const GRANT_EXPIRES_AT: u64 = 2_000;
pub(super) const PROMOTION_EFFECT_SEQUENCE: u64 = 0;
pub(super) const OBSERVATION_BYTES: u64 = 64;

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn intent(label: &str, class: RolloutIntentReleaseClass) -> RolloutEffectIntent {
    RolloutEffectIntent {
        intent_ref: WorldEffectIntentRef::new(reference(&format!("intent:{label}"))).expect("intent ref"),
        semantic_ref: WorldSemanticIntentRef::new(reference(&format!("semantic:{label}"))).expect("semantic ref"),
        handler_ref: WorldPromotionHandlerRef::new(reference(&format!("handler:{label}"))).expect("handler ref"),
        adapter_ref: WorldPromotionAdapterRef::new(reference(&format!("adapter:{label}"))).expect("adapter ref"),
        release_class: Some(class),
    }
}

pub(super) fn promotion_request() -> RolloutRequest {
    let policy_ref = WorldHeadPolicyRef::new(reference("promotion-policy")).expect("policy ref");
    let request = RolloutRequest {
        operation_ref: WorldPromotionOperationRef::new(reference("promotion-operation")).expect("operation ref"),
        branch_id: TipBranchId::new("release").expect("branch"),
        branch_class: TipBranchClass::Candidate,
        expected_head: molten_core::world_commit::WorldCommitRef::new(reference("active")).expect("active commit"),
        candidate_head: molten_core::world_commit::WorldCommitRef::new(reference("candidate"))
            .expect("candidate commit"),
        expected_generation: CURRENT_GENERATION,
        policy_ref: policy_ref.clone(),
        authority: RolloutAuthorityObservation {
            authority_ref: WorldPromotionAuthorityRef::new(reference("promotion-authority")).expect("authority ref"),
            policy_ref,
            observed_generation: CURRENT_GENERATION,
            admitted: true,
        },
        intent_closure_complete: true,
        simulation_only: false,
        intents: vec![
            intent("release", RolloutIntentReleaseClass::Release),
            intent("retain", RolloutIntentReleaseClass::Retain),
        ],
        bounds: RolloutBounds::standard(),
    };
    assert_ne!(request.expected_head, request.candidate_head);
    assert_eq!(request.intents.len(), 2);
    request
}

pub(super) fn seed_head(storage: &molten_node_host::node_state::Scope, request: &RolloutRequest) {
    let mut head_store = molten_world_head::LocalTipLedger::open(storage).expect("head store");
    let state = TipState {
        branch_id: request.branch_id.clone(),
        branch_class: request.branch_class,
        head: request.expected_head.clone(),
        generation: request.expected_generation,
        policy_ref: request.policy_ref.clone(),
    };
    let claim_ref = WorldHeadClaimRef::new(reference("seed-claim")).expect("claim ref");
    let plan = TipTransitionPlan {
        claim_ref: claim_ref.clone(),
        before: None,
        after: state,
        choregraph_before_identity: None,
        choregraph_after_identity: reference("seed-choregraph"),
        currentness: TipCurrentnessClass::RelativeToObservedStore,
    };
    let statement_ref = WorldHeadStatementRef::new(reference("seed-statement")).expect("statement ref");
    let receipt = molten_world_head::canonical_tip_transition_receipt(&molten_world_head::TipTransitionReceiptInput {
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
            Ok(molten_world_head::TipFreshAdmission {
                authentication_passed: true,
                authority: TipAuthorityObservation {
                    authority_ref: WorldHeadAuthorityRef::new(reference("seed-authority")).expect("authority ref"),
                    policy_ref: request.policy_ref.clone(),
                    admitted: true,
                    observed_generation: 0,
                },
            })
        })
        .expect("seed head");
    assert_eq!(outcome, molten_world_head::TipMutationOutcome::Applied);
    assert!(plan.before.is_none());
}

pub(super) fn expected_initial_attempt(reservation: &RolloutReleaseReservation) -> WorldReleaseAttemptRef {
    let mut hasher = blake3::Hasher::new_derive_key("onixresearch.molten.world-promotion.transaction-attempt.v1");
    for field in [reservation.reservation_ref.as_str(), reservation.operation_ref.as_str()] {
        let length_bytes = u64::try_from(field.len()).expect("field length");
        hasher.update(&length_bytes.to_be_bytes());
        hasher.update(field.as_bytes());
    }
    WorldReleaseAttemptRef::new(format!("blake3:{}", hasher.finalize().to_hex())).expect("attempt ref")
}

pub(super) struct AdmittedCurrent;

impl WorldPromotionCurrentPort for AdmittedCurrent {
    fn observe_transaction(
        &mut self,
        plan: &RolloutBlueprint,
    ) -> molten_node_host::error::Result<RolloutTransactionFacts> {
        Ok(RolloutTransactionFacts {
            grant: RolloutPermit {
                branch_id: plan.before.branch_id.clone(),
                authority_ref: plan.authority_ref.clone(),
                policy_ref: plan.after.policy_ref.clone(),
                generation: plan.before.generation,
                admitted: true,
                target: RolloutPermitTarget::Promote {
                    candidate_head: plan.after.head.clone(),
                },
                nonce: RolloutPermitNonce::new(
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

pub(super) struct AdmittedDispatch;

impl WorldEffectAdmissionPort for AdmittedDispatch {
    fn observe_dispatch(
        &mut self,
        _plan: &RolloutBlueprint,
        _reservation: &RolloutReleaseReservation,
    ) -> molten_node_host::error::Result<RolloutSendFacts> {
        Ok(RolloutSendFacts {
            observed_generation: CURRENT_GENERATION + 1,
            authority_admitted: true,
            policy_admitted: true,
            capability_admitted: true,
            handler_matches: true,
            adapter_matches: true,
        })
    }
}

pub(super) struct FixedDispatcher(pub(super) RolloutAttemptObservation);

impl WorldEffectDispatcherPort for FixedDispatcher {
    fn dispatch(&mut self, _plan: &RolloutSendPlan) -> molten_node_host::error::Result<RolloutAttemptObservation> {
        Ok(self.0.clone())
    }
}

pub(super) struct NoopReceipts;

impl WorldPromotionReceiptPort for NoopReceipts {
    fn publish_promotion_receipt(
        &mut self,
        _receipt: &molten_world_promotion::CanonicalRolloutRecord,
    ) -> molten_node_host::error::Result<()> {
        Ok(())
    }
}

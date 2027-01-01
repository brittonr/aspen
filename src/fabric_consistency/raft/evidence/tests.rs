use super::*;

const STARTUP_EVIDENCE_COUNT: usize = 2;
const RECOVERY_EVIDENCE_COUNT: usize = 3;
const FIRST_OBSERVATION_SEQUENCE: u32 = 0;

// r[verify molten.fabric_consistency.evidence_granularity]
#[test]
fn selected_records_milestones_and_suppresses_heartbeat_receipts() {
    let (plan, state) = start_plan();
    let mut ledger = ReplicaLedger::new(&plan).expect("evidence ledger");
    assert_eq!(ledger.records().len(), STARTUP_EVIDENCE_COUNT);
    assert_eq!(ledger.records()[0].kind, ReplicaKind::GroupAdmission);
    assert_eq!(ledger.records()[1].kind, ReplicaKind::Configuration);

    ledger
        .observe(
            &state,
            &ReplicaEvent::HeartbeatTimeout,
            &ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
                next: state.clone(),
                observations: Vec::new(),
                transport_failures: Vec::new(),
            }),
        )
        .expect("suppressed heartbeat");
    assert_eq!(ledger.records().len(), STARTUP_EVIDENCE_COUNT);
    assert_eq!(ledger.suppressed_heartbeat_count(), 1);

    let mut leader = state.clone();
    leader.role = ReplicaRole::Leader;
    leader.current_term = INITIAL_LOG_INDEX;
    leader.match_index.insert(super::tests::NODE_B.to_string(), INITIAL_LOG_INDEX);
    let mut committed = leader.clone();
    committed.commit_index = INITIAL_LOG_INDEX;
    committed.last_applied = INITIAL_LOG_INDEX;
    ledger
        .observe(
            &leader,
            &ReplicaEvent::Message {
                envelope: vote_envelope(&leader),
            },
            &ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
                next: committed.clone(),
                observations: vec![observation(ReplicaEffectKind::PersistCommit, "selected-commit")],
                transport_failures: Vec::new(),
            }),
        )
        .expect("selected commit evidence");
    let request_ref = super::tests::test_ref("selected-read-request");
    let mut read_pending = committed.clone();
    read_pending.pending_reads.insert(request_ref.clone(), PendingReplicaRead {
        request_ref: request_ref.clone(),
        term: committed.current_term,
        required_index: committed.commit_index,
        acknowledgements: std::collections::BTreeSet::from([super::tests::NODE_A.to_string()]),
    });
    ledger
        .observe(
            &read_pending,
            &ReplicaEvent::Message {
                envelope: read_acknowledgement_envelope(&read_pending, &request_ref),
            },
            &ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
                next: committed.clone(),
                observations: vec![observation(ReplicaEffectKind::ReadOutcome, "selected-read")],
                transport_failures: Vec::new(),
            }),
        )
        .expect("selected read evidence");
    assert_selected_quorum_reads(&ledger, &committed);
}

/// The commit and read records carry quorum evidence from both voters, and aggregate health stays
/// unadmitted.
fn assert_selected_quorum_reads(ledger: &ReplicaLedger, committed: &ReplicaState) {
    let commit = ledger.records().iter().find(|record| record.kind == ReplicaKind::Commit).expect("commit evidence");
    assert!(commit.quorum_evidence_ref.is_some());
    assert_eq!(commit.quorum_members, vec![super::tests::NODE_A.to_string(), super::tests::NODE_B.to_string()]);
    let read = ledger
        .records()
        .iter()
        .find(|record| record.kind == ReplicaKind::ReadCurrentness)
        .expect("read evidence");
    assert!(read.quorum_evidence_ref.is_some());
    assert_eq!(read.quorum_members, vec![super::tests::NODE_A.to_string(), super::tests::NODE_B.to_string()]);

    let health = ledger.aggregate_health(committed, ProductionClaim::Denied).expect("aggregate health");
    assert_eq!(health.status, "healthy");
    assert!(!health.production_admitted);
    crate::codec::validate_content_ref(&health.evidence_ref).expect("health evidence ref");
}

// r[verify molten.fabric_consistency.final_validation]
#[test]
fn offline_quorum_validation_accepts_distinct_admitted_majority_and_rejects_false_quorum() {
    let valid = quorum(vec![super::tests::NODE_A.to_string(), super::tests::NODE_B.to_string()]);
    let accepted = validate_replica_quorum(&valid).expect("distinct admitted quorum");
    assert_eq!(accepted.acknowledgement_members, vec![
        super::tests::NODE_A.to_string(),
        super::tests::NODE_B.to_string()
    ]);

    let mut duplicate = valid.clone();
    duplicate.acknowledgement_members = vec![super::tests::NODE_A.to_string(), super::tests::NODE_A.to_string()];
    let duplicate_error = validate_replica_quorum(&duplicate).expect_err("duplicate voter must deny");
    assert!(duplicate_error.to_string().contains("duplicate acknowledgements"));

    let mut minority = valid.clone();
    minority.acknowledgement_members = vec![super::tests::NODE_A.to_string()];
    let minority_error = validate_replica_quorum(&minority).expect_err("minority must deny");
    assert!(minority_error.to_string().contains("required distinct admitted acknowledgements"));

    let mut outsider = valid;
    outsider.acknowledgement_members = vec![super::tests::NODE_A.to_string(), "node-outside-membership".to_string()];
    let outsider_error = validate_replica_quorum(&outsider).expect_err("outsider must deny");
    assert!(outsider_error.to_string().contains("outside admitted membership"));
}

// r[verify molten.fabric_consistency.evidence_granularity]
#[test]
fn capacity_saturates_without_growth_and_failure_is_selected_when_space_exists() {
    let (plan, state) = start_plan();
    let mut bounded = ReplicaLedger::with_capacity(&plan, STARTUP_EVIDENCE_COUNT).expect("bounded ledger");
    bounded
        .observe(&state, &ReplicaEvent::Stop, &ReplicaExecutionOutcome::Denied {
            retained: state.clone(),
            diagnostic: "injected denial".to_string(),
        })
        .expect("bounded failure observation");
    assert!(bounded.saturated());
    assert_eq!(bounded.records().len(), STARTUP_EVIDENCE_COUNT);

    let mut selected = ReplicaLedger::new(&plan).expect("selected failure ledger");
    selected
        .observe(&state, &ReplicaEvent::Stop, &ReplicaExecutionOutcome::Denied {
            retained: state.clone(),
            diagnostic: "selected denial".to_string(),
        })
        .expect("selected failure");
    assert_eq!(selected.records().last().expect("failure record").kind, ReplicaKind::Failure);
}

// r[verify molten.fabric_consistency.evidence_granularity]
#[test]
fn recovery_startup_selects_one_recovery_record() {
    let (mut plan, mut state) = start_plan();
    let mut snapshot = ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: state.profile.group_binding_ref.clone(),
        membership_ref: state.membership.membership_ref.clone(),
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
        last_included_index: INITIAL_LOG_INDEX,
        last_included_term: INITIAL_LOG_INDEX,
        application_state_ref: super::tests::test_ref("evidence-recovery-application"),
        completed_requests: Default::default(),
    };
    snapshot.snapshot_ref = snapshot_ref(&snapshot).expect("evidence snapshot identity");
    state.snapshot = Some(snapshot.clone());
    state.commit_index = INITIAL_LOG_INDEX;
    state.last_applied = INITIAL_LOG_INDEX;
    plan.state = state;
    plan.initial_effects = vec![ReplicaEffect::RestoreApplicationSnapshot { snapshot }];
    let ledger = ReplicaLedger::new(&plan).expect("recovery evidence ledger");
    assert_eq!(ledger.records().len(), RECOVERY_EVIDENCE_COUNT);
    assert_eq!(ledger.records().last().expect("recovery record").kind, ReplicaKind::Recovery);
}

fn start_plan() -> (ReplicaStartPlan, ReplicaState) {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    (
        ReplicaStartPlan {
            state: state.clone(),
            service_id: group.service_id,
            application_manifest_ref: group.application_manifest_ref,
            initial_effects: Vec::new(),
            port_binding_refs: Vec::new(),
            production_admitted: false,
            production_admission_ref: super::production_admission_decision().expect("production decision").receipt_ref,
        },
        state,
    )
}

fn observation(kind: ReplicaEffectKind, label: &str) -> ReplicaEffectObservation {
    ReplicaEffectObservation {
        sequence: FIRST_OBSERVATION_SEQUENCE,
        kind,
        evidence_ref: super::tests::test_ref(label),
    }
}

fn vote_envelope(state: &ReplicaState) -> ReplicaMessageEnvelope {
    ReplicaMessageEnvelope {
        group_binding_ref: state.profile.group_binding_ref.clone(),
        service_generation: state.profile.service_generation,
        from: super::tests::NODE_B.to_string(),
        to: super::tests::NODE_A.to_string(),
        message: Message::VoteResponse {
            term: INITIAL_LOG_INDEX,
            voter_id: super::tests::NODE_B.to_string(),
            granted: true,
            config_epoch: state.membership.config_epoch,
            fencing_epoch: state.profile.fencing_epoch,
        },
    }
}

fn read_acknowledgement_envelope(state: &ReplicaState, request_ref: &str) -> ReplicaMessageEnvelope {
    ReplicaMessageEnvelope {
        group_binding_ref: state.profile.group_binding_ref.clone(),
        service_generation: state.profile.service_generation,
        from: super::tests::NODE_B.to_string(),
        to: super::tests::NODE_A.to_string(),
        message: Message::ReadAcknowledgement {
            term: state.current_term,
            follower_id: super::tests::NODE_B.to_string(),
            request_ref: request_ref.to_string(),
            config_epoch: state.membership.config_epoch,
            fencing_epoch: state.profile.fencing_epoch,
        },
    }
}

fn quorum(acknowledgement_members: Vec<String>) -> ReplicaQuorum {
    ReplicaQuorum {
        boundary: ReplicaQuorumBoundary::Commit,
        group_binding_ref: super::tests::test_ref("quorum-group"),
        membership_ref: super::tests::test_ref("quorum-membership"),
        config_epoch: INITIAL_LOG_INDEX,
        term: INITIAL_LOG_INDEX,
        index: INITIAL_LOG_INDEX,
        admitted_voters: vec![
            super::tests::NODE_A.to_string(),
            super::tests::NODE_B.to_string(),
            super::tests::NODE_C.to_string(),
        ],
        acknowledgement_members,
        source_ref: super::tests::test_ref("quorum-source"),
    }
}

#[test]
fn transport_loss_degrades_health_until_a_successful_transport_round() {
    let (plan, state) = start_plan();
    let mut ledger = ReplicaLedger::new(&plan).expect("ledger");
    let outcome = ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
        next: state.clone(),
        observations: vec![observation(
            ReplicaEffectKind::ArmElectionTimer,
            "timer-after-send-loss",
        )],
        transport_failures: vec![ReplicaSendFailureObservation {
            sequence: 0,
            diagnostic: "peer unavailable".to_string(),
        }],
    });
    ledger
        .observe(&state, &ReplicaEvent::HeartbeatTimeout, &outcome)
        .expect("transport failure evidence");
    let failure = ledger.records().last().expect("failure record");
    assert_eq!(failure.kind, ReplicaKind::Failure);
    assert!(failure.quorum_evidence_ref.is_none());
    assert!(failure.quorum_members.is_empty());
    let degraded = ledger.aggregate_health(&state, ProductionClaim::Denied).expect("degraded health");
    assert_eq!(degraded.status, "degraded");
    assert_eq!(degraded.diagnostic.as_deref(), Some("peer unavailable"));
    assert_eq!(ledger.suppressed_heartbeat_count(), 0);

    let local_only = ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
        next: state.clone(),
        observations: vec![observation(ReplicaEffectKind::ArmElectionTimer, "local-only-timer")],
        transport_failures: Vec::new(),
    });
    ledger.observe(&state, &ReplicaEvent::HeartbeatTimeout, &local_only).expect("local event");
    assert_eq!(ledger.aggregate_health(&state, ProductionClaim::Denied).expect("still degraded").status, "degraded");

    let delivered = ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
        next: state.clone(),
        observations: vec![observation(ReplicaEffectKind::Send, "recovered-send")],
        transport_failures: Vec::new(),
    });
    ledger.observe(&state, &ReplicaEvent::HeartbeatTimeout, &delivered).expect("transport recovery");
    let healthy = ledger.aggregate_health(&state, ProductionClaim::Denied).expect("recovered health");
    assert_eq!(healthy.status, "healthy");
    assert!(healthy.diagnostic.is_none());
    assert_ne!(healthy.evidence_ref, degraded.evidence_ref);
    assert_eq!(ledger.records().last().expect("retained failure history").kind, ReplicaKind::Failure);
}

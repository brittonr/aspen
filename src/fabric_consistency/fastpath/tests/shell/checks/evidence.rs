//! The fast path's bounded evidence ledger and its offline run-directory verifier. The ledger holds
//! the admission record first and view-boundary records linked to it, refuses records that fail
//! validation, and the verifier re-derives every ref from the run directory alone: it accepts the
//! directory the shell wrote and rejects one whose records were tampered with.

type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Ledger = crate::fabric_consistency::fastpath::shell::FastPathLedger;
type RunIssue = crate::fabric_consistency::fastpath::shell::RunIssue;

fn scope() -> molten_fastpath_core::acceleration::ledger::EvidenceScope {
    molten_fastpath_core::acceleration::ledger::EvidenceScope {
        group_ref: super::super::solo::group_ref(),
        service_profile_ref: "fastpath-service-profile-v1".to_owned(),
        acceleration: molten_fastpath_core::acceleration::blueprint::ProfileIdentity {
            acceleration_id: "molten-fastpath-acceleration".to_owned(),
            version: 1,
        },
        generation: 1,
        base: molten_fastpath_core::acceleration::blueprint::BaseEngineIdentity {
            algorithm_profile: molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_ALGORITHM_PROFILE.to_owned(),
            implementation_profile: molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_IMPLEMENTATION_PROFILE
                .to_owned(),
            implementation_ref: "blake3:live-raft-static-v1-implementation".to_owned(),
        },
        environment_ref: "loopback-experimental-v1".to_owned(),
        config_epoch: super::super::solo::CONFIG_EPOCH,
        fencing_epoch: super::super::solo::FENCING_EPOCH,
    }
}

fn admission() -> Payload {
    Payload::Admission(molten_fastpath_core::acceleration::ledger::AdmissionEvidence {
        selection: molten_fastpath_core::envelope::SelectionMode::DeterministicSimulation,
        outcome: molten_fastpath_core::acceleration::ledger::AdmissionOutcome::Admitted,
        issues: Vec::new(),
        voters: super::super::solo::VOTERS.iter().map(|voter| (*voter).to_owned()).collect(),
        replica_profile_ref: "live-raft-replica-profile-v1".to_owned(),
        placement_ref: "static-placement-v1".to_owned(),
    })
}

fn empty_ledger() -> Ledger {
    let non_claims = molten_fastpath_core::acceleration::blueprint::required_non_claims()
        .iter()
        .map(|claim| (*claim).to_owned())
        .collect();
    Ledger::new(scope(), super::super::resources(), non_claims)
}

/// The admission record, then leader `super::super::solo::A`'s view-boundary evidence from a run
/// with a recovery, two fast commits, and a view change.
fn run_ledger() -> Ledger {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    for (sequence, key) in [(1, "k1"), (2, "k2")] {
        trio.submit(&super::super::operation("session-a", sequence), key);
    }
    trio.append_proposals();
    trio.commit_all();
    trio.elect_and_resume(super::super::solo::B);
    let mut ledger = empty_ledger();
    ledger.append(admission()).expect("admission").expect("admission recorded");
    for (_, effect) in trio.effects.into_iter().filter(|(id, _)| id == super::super::solo::A) {
        if let Effect::Evidence(payload) = effect {
            ledger.append(*payload).expect("evidence").expect("evidence recorded");
        }
    }
    ledger
}

fn record_path(sequence: usize) -> molten_node_host::node_state::RelativePath {
    molten_node_host::node_state::RelativePath::parse(&format!("fastpath-evidence/record-{sequence:04}.preserves"))
        .expect("record path")
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn the_verifier_accepts_the_run_directory_the_runtime_wrote() {
    let ledger = run_ledger();
    let is_recovered = ledger.entries().iter().any(|entry| matches!(entry.record.payload, Payload::Recovery(_)));
    assert!(is_recovered, "the run recorded its recovery");
    assert!(ledger.entries().len() >= 4, "admission, recovery, view transition, fast-commit range");
    let (_root, storage) = super::super::risks::durable::storage();
    crate::fabric_consistency::fastpath::shell::write_run(&storage, &ledger).expect("write run");
    let verification = crate::fabric_consistency::fastpath::shell::check_run(&storage).expect("verify run");
    assert!(verification.is_valid(), "{:?}", verification.issues);
    let refs: Vec<String> = ledger.entries().iter().map(|entry| entry.record_ref.clone()).collect();
    assert_eq!(verification.record_refs, refs);
    assert_eq!(verification.ledger_ref, ledger.ledger_ref().expect("ledger ref"));
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn the_verifier_rejects_tampered_and_swapped_records() {
    let ledger = run_ledger();
    let (_root, storage) = super::super::risks::durable::storage();
    crate::fabric_consistency::fastpath::shell::write_run(&storage, &ledger).expect("write run");
    let mut tampered = ledger.entries()[1].bytes.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    storage.write(&record_path(1), &tampered).expect("tamper");
    storage.write(&record_path(2), &ledger.entries()[3].bytes).expect("swap");
    let verification = crate::fabric_consistency::fastpath::shell::check_run(&storage).expect("verify run");
    assert!(!verification.is_valid());
    assert_eq!(verification.issues, vec![RunIssue::RecordRefMismatch(1), RunIssue::RecordRefMismatch(2)]);
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn a_run_directory_without_its_manifest_does_not_verify() {
    let (_root, storage) = super::super::risks::durable::storage();
    assert!(crate::fabric_consistency::fastpath::shell::check_run(&storage).is_err());
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn the_ledger_requires_one_admission_first_and_refuses_invalid_records() {
    let mut ledger = empty_ledger();
    let transition = Payload::ViewTransition(molten_fastpath_core::acceleration::ledger::ViewTransition {
        from: molten_fastpath_core::acceleration::ledger::ViewEpoch {
            acceleration_view: 0,
            base_term: 0,
            fencing_epoch: 1,
        },
        to: molten_fastpath_core::acceleration::ledger::ViewEpoch {
            acceleration_view: 1,
            base_term: 1,
            fencing_epoch: 1,
        },
        cause: molten_fastpath_core::acceleration::ledger::ViewCause::RecoveryResumed,
    });
    assert!(ledger.append(transition.clone()).is_err(), "no record before the admission");
    ledger.append(admission()).expect("admission").expect("recorded");
    assert!(ledger.append(admission()).is_err(), "exactly one admission");
    let unbounded = Payload::Recovery(molten_fastpath_core::acceleration::ledger::RecoveryEvidence {
        last_normal_view: 0,
        resumed_view: 1,
        base_term: 1,
        ordered: (1..=u64::from(super::super::RESOURCE_BOUND) + 1)
            .map(|sequence| super::super::operation("s", sequence))
            .collect(),
        marker_ref: "recovery-marker:view-1:sealed-5".to_owned(),
        marker_index: 7,
    });
    assert_eq!(ledger.append(unbounded).expect("refusal is not an error"), None);
    assert_eq!(ledger.refused(), 1, "an unbounded recovery set is refused, never stored");
    assert!(ledger.append(transition).expect("transition").is_some());
    assert_eq!(ledger.entries().len(), 2);
}

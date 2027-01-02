use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

struct TransmissionSpec<'a> {
    id: &'a str,
    destination: &'a str,
    eligible_at_tick: u64,
}

fn transmission(spec: TransmissionSpec<'_>) -> SimulatedTransmission {
    SimulatedTransmission {
        transmission_id: spec.id.to_string(),
        destination: spec.destination.to_string(),
        port_id: "molten.fabric.simulation.transport".to_string(),
        request_ref: content_ref('t'),
        generation: TEST_GENERATION,
        submitted_at_tick: FIRST_VIRTUAL_TICK,
        eligible_at_tick: spec.eligible_at_tick,
    }
}

#[test]
fn transport_delay_postpones_delivery_eligibility() {
    let mut transport = SimulatedTransportState::default();
    transport
        .submit(transmission(TransmissionSpec {
            id: "tx-a",
            destination: "node-a",
            eligible_at_tick: FIRST_VIRTUAL_TICK,
        }))
        .expect("submit");

    transport.delay_transmission("tx-a", SECOND_READY_TICK).expect("delay");

    assert!(transport.eligible_deliveries(FIRST_READY_TICK).is_empty());
    let eligible = transport.eligible_deliveries(SECOND_READY_TICK);
    assert_eq!(eligible.len(), 1);
    assert_eq!(eligible[0].kind, SchedulerChoiceKind::MessageDelivery);
    assert_eq!(eligible[0].choice_id, message_delivery_choice_id("tx-a"));
    assert_eq!(eligible[0].ready_at_tick, SECOND_READY_TICK);
    assert_eq!(transport.next_readiness(FIRST_READY_TICK), Some(SECOND_READY_TICK));
    let delivered = transport.deliver("tx-a", SECOND_READY_TICK).expect("delayed delivery");
    assert_eq!(delivered.transmission_id, "tx-a");
    assert!(transport.pending().is_empty());
    assert_eq!(transport.delivered().len(), 1);
}

#[test]
fn transport_drop_removes_delivery_and_records_the_drop() {
    let mut transport = SimulatedTransportState::default();
    transport
        .submit(transmission(TransmissionSpec {
            id: "tx-a",
            destination: "node-a",
            eligible_at_tick: FIRST_VIRTUAL_TICK,
        }))
        .expect("submit");

    let dropped = transport.drop_transmission("tx-a").expect("drop");

    assert_eq!(dropped.transmission_id, "tx-a");
    assert!(transport.pending().is_empty());
    assert!(transport.eligible_deliveries(SECOND_READY_TICK).is_empty());
    assert_eq!(transport.dropped().len(), 1);
    assert!(matches!(
        transport.deliver("tx-a", SECOND_READY_TICK),
        Err(TransportIssue::UnknownTransmission(id)) if id == "tx-a"
    ));
}

#[test]
fn transport_partition_blocks_until_heal_and_delivers_after() {
    let mut transport = SimulatedTransportState::default();
    transport
        .submit(transmission(TransmissionSpec {
            id: "tx-a",
            destination: "node-a",
            eligible_at_tick: FIRST_VIRTUAL_TICK,
        }))
        .expect("submit");
    transport
        .open_partition(SimulatedPartition {
            fault_id: "partition-node-a".to_string(),
            destination: "node-a".to_string(),
            heals_at_tick: SECOND_READY_TICK,
        })
        .expect("partition");

    assert!(transport.is_destination_blocked("node-a"));
    assert!(transport.eligible_deliveries(FIRST_READY_TICK).is_empty());
    transport.heal_ready_partitions(FIRST_READY_TICK);
    assert_eq!(transport.partitions().len(), 1);
    assert!(transport.eligible_deliveries(SECOND_READY_TICK).is_empty());

    transport.heal_ready_partitions(SECOND_READY_TICK);

    assert_eq!(transport.healed().len(), 1);
    let eligible = transport.eligible_deliveries(SECOND_READY_TICK);
    assert_eq!(eligible.len(), 1);
    transport.deliver("tx-a", SECOND_READY_TICK).expect("delivery after heal");
    assert_eq!(transport.delivered().len(), 1);
}

#[test]
fn transport_denies_unbounded_pending_and_partition_overflow() {
    let mut transport = SimulatedTransportState::default();
    for index in 0..MAX_PENDING_TRANSMISSIONS {
        let id = format!("tx-{index}");
        transport
            .submit(transmission(TransmissionSpec {
                id: &id,
                destination: "node-a",
                eligible_at_tick: FIRST_VIRTUAL_TICK,
            }))
            .expect("bounded submit");
    }
    let overflow = transport
        .submit(transmission(TransmissionSpec {
            id: "tx-overflow",
            destination: "node-a",
            eligible_at_tick: FIRST_VIRTUAL_TICK,
        }))
        .expect_err("pending bound must deny");
    assert!(
        matches!(overflow, TransportIssue::PendingOverflow { actual, maximum } if actual == MAX_PENDING_TRANSMISSIONS + 1
        && maximum == MAX_PENDING_TRANSMISSIONS)
    );
    let mut partitions = SimulatedTransportState::default();
    for index in 0..MAX_ACTIVE_PARTITIONS {
        partitions
            .open_partition(SimulatedPartition {
                fault_id: format!("fault-{index}"),
                destination: "node-a".to_string(),
                heals_at_tick: NEVER_HEALS_TICK,
            })
            .expect("bounded partition");
    }
    let partition_overflow = partitions
        .open_partition(SimulatedPartition {
            fault_id: "fault-overflow".to_string(),
            destination: "node-b".to_string(),
            heals_at_tick: NEVER_HEALS_TICK,
        })
        .expect_err("partition bound must deny");
    assert!(
        matches!(partition_overflow, TransportIssue::PartitionOverflow { actual, maximum } if actual == MAX_ACTIVE_PARTITIONS + 1
        && maximum == MAX_ACTIVE_PARTITIONS)
    );
}

fn storage_operation(id: &str, eligible_at_tick: u64) -> SimulatedStorageOperation {
    SimulatedStorageOperation {
        operation_id: id.to_string(),
        port_id: "molten.fabric.simulation.durable-state".to_string(),
        owner_node_id: "node-a".to_string(),
        request_ref: content_ref('f'),
        phase: simulation_fault_phase(SimulationFaultKind::Delay),
        submission_ordinal: FIRST_WORKLOAD_SEQUENCE,
        submitted_at_tick: FIRST_VIRTUAL_TICK,
        eligible_at_tick,
    }
}

#[test]
fn storage_completion_holds_head_of_line_and_applies_in_order() {
    let mut storage = SimulatedStorageState::default();
    storage.submit(storage_operation("op-a", FIRST_VIRTUAL_TICK)).expect("submit a");
    storage.submit(storage_operation("op-b", FIRST_VIRTUAL_TICK)).expect("submit b");

    storage.hold_completion("op-a", SECOND_READY_TICK).expect("hold head");

    assert!(storage.eligible_completions(FIRST_VIRTUAL_TICK).is_empty());
    assert!(matches!(
        storage.complete("op-b", FIRST_VIRTUAL_TICK),
        Err(StorageIssue::NotEligible(id)) if id == "op-b"
    ));
    let eligible = storage.eligible_completions(SECOND_READY_TICK);
    assert_eq!(eligible.len(), 1);
    assert_eq!(eligible[0].choice_id, storage_completion_choice_id("op-a"));
    let entry = storage.complete("op-a", SECOND_READY_TICK).expect("held head completes");
    assert_eq!(entry.request_ref, content_ref('f'));
    let next = storage.complete("op-b", SECOND_READY_TICK).expect("next in line completes");
    assert_eq!(storage.durable_image().entries().len(), 2);
    assert!(storage.durable_image().entries()[0].submission_ordinal <= next.submission_ordinal);
    assert_eq!(storage.completed_ids().len(), 2);
}

#[test]
fn storage_crash_recovers_from_the_durable_image_only() {
    let mut storage = SimulatedStorageState::default();
    storage.submit(storage_operation("op-a", FIRST_VIRTUAL_TICK)).expect("submit a");
    storage.complete("op-a", FIRST_VIRTUAL_TICK).expect("complete a");
    storage.submit(storage_operation("op-b", FIRST_VIRTUAL_TICK)).expect("submit b");

    let lost = storage.crash_and_recover();

    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].operation_id, "op-b");
    assert_eq!(storage.durable_image().entries().len(), 1);
    assert_eq!(storage.durable_image().entries()[0].entry_id, "op-a");
    assert!(storage.submitted().is_empty());
    assert_eq!(storage.lost_on_crash().len(), 1);
    assert_eq!(recovery_class_for_operation(&lost[0]), crate::world_faults::RecoveryClass::Uncertain);
    let mut durable_operation = storage_operation("op-c", FIRST_VIRTUAL_TICK);
    durable_operation.phase = crate::world_faults::FaultPhase::AfterDurableWrite;
    assert_eq!(
        recovery_class_for_operation(&durable_operation),
        crate::world_faults::RecoveryClass::AlreadyComplete
    );
}

#[test]
fn storage_denies_duplicate_and_unbounded_submissions() {
    let mut storage = SimulatedStorageState::default();
    storage.submit(storage_operation("op-a", FIRST_VIRTUAL_TICK)).expect("submit a");
    let duplicate = storage.submit(storage_operation("op-a", FIRST_VIRTUAL_TICK)).expect_err("duplicate id must deny");
    assert!(matches!(duplicate, StorageIssue::DuplicateOperationId(id) if id == "op-a"));
    let mut full = SimulatedStorageState::default();
    for index in 0..MAX_SUBMITTED_OPERATIONS {
        full.submit(storage_operation(&format!("op-{index}"), FIRST_VIRTUAL_TICK)).expect("bounded submit");
    }
    let overflow = full
        .submit(storage_operation("op-overflow", FIRST_VIRTUAL_TICK))
        .expect_err("submitted bound must deny");
    assert!(
        matches!(overflow, StorageIssue::SubmittedOverflow { actual, maximum } if actual == MAX_SUBMITTED_OPERATIONS + 1
        && maximum == MAX_SUBMITTED_OPERATIONS)
    );
    let mut empty = SimulatedStorageState::default();
    assert!(matches!(
        empty.complete("missing", FIRST_VIRTUAL_TICK),
        Err(StorageIssue::UnknownOperation(id)) if id == "missing"
    ));
}

#[test]
fn every_fault_kind_maps_onto_the_world_fault_phase_contract() {
    let kinds = [
        SimulationFaultKind::Delay,
        SimulationFaultKind::Drop,
        SimulationFaultKind::Duplicate,
        SimulationFaultKind::Reorder,
        SimulationFaultKind::Partition,
        SimulationFaultKind::Reset,
        SimulationFaultKind::BoundedCorruption,
        SimulationFaultKind::CapacityExhaustion,
        SimulationFaultKind::Pause,
        SimulationFaultKind::Crash,
        SimulationFaultKind::Restart,
        SimulationFaultKind::ClockSkew,
        SimulationFaultKind::ClockJump,
        SimulationFaultKind::AuthorityRevocation,
        SimulationFaultKind::MembershipChange,
        SimulationFaultKind::PlacementReplacement,
        SimulationFaultKind::ConsistencyQuorumLoss,
    ];
    assert_eq!(kinds.len(), EXPECTED_FAULT_KIND_COUNT);

    assert_eq!(
        simulation_fault_phase(SimulationFaultKind::Delay),
        crate::world_faults::FaultPhase::AfterPossibleSubmit
    );
    assert_eq!(simulation_fault_phase(SimulationFaultKind::Crash), crate::world_faults::FaultPhase::ProcessRestart);
    assert_eq!(
        simulation_fault_phase(SimulationFaultKind::Restart),
        crate::world_faults::FaultPhase::ProcessRestart
    );
    assert_eq!(simulation_fault_phase(SimulationFaultKind::Drop), crate::world_faults::FaultPhase::BeforeResponse);
    assert_eq!(
        simulation_fault_phase(SimulationFaultKind::CapacityExhaustion),
        crate::world_faults::FaultPhase::BeforeSubmit
    );
    assert_eq!(
        simulation_fault_phase(SimulationFaultKind::BoundedCorruption),
        crate::world_faults::FaultPhase::AfterDurableWrite
    );
    for kind in kinds {
        let phase = simulation_fault_phase(kind);
        let mut operation = storage_operation("op-x", FIRST_VIRTUAL_TICK);
        operation.phase = phase;
        assert_eq!(
            crate::world_faults::expected_recovery_for_phase(phase),
            recovery_class_for_operation(&operation),
            "recovery contract covers {}",
            kind.as_str()
        );
    }
}

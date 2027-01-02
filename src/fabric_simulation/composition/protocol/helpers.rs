use super::super::*;

pub(in super::super) fn workload_choice_id(sequence: u64) -> String {
    format!("workload-{sequence:0width$}", width = REFERENCE_CHOICE_ID_WIDTH)
}

pub(in super::super) fn reference_node_id(kind: crate::fabric::ReferenceSystemKind) -> String {
    format!("node-{}", kind.as_str())
}

pub(in super::super) fn reference_invariants() -> Vec<SimulationInvariant> {
    let mut invariants =
        REQUIRED_UNIVERSAL_INVARIANTS.into_iter().map(SimulationInvariant::Universal).collect::<Vec<_>>();
    invariants.extend([
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            invariant_id: "transaction-version-monotonic".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            invariant_id: "conflict-does-not-mutate".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::ReplicatedLog,
            invariant_id: "log-offsets-contiguous".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::ReplicatedLog,
            invariant_id: "retention-follows-replication".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::DistributedScheduler,
            invariant_id: "single-authoritative-completion".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::DistributedScheduler,
            invariant_id: "completion-requires-current-lease".to_string(),
        },
    ]);
    debug_assert!(invariants.len() > REQUIRED_UNIVERSAL_INVARIANTS.len());
    debug_assert_eq!(invariants.len(), REQUIRED_UNIVERSAL_INVARIANTS.len().saturating_add(6));
    invariants
}

pub(in super::super) struct WorkloadObservationRefs {
    pub(in super::super) state_ref: String,
    pub(in super::super) history_ref: String,
    pub(in super::super) port_event_ref: String,
    pub(in super::super) projection_ref: String,
}

pub(in super::super) fn workload_observation(
    step: &SimulationWorkloadStep,
    generation: u64,
    refs: WorkloadObservationRefs,
) -> crate::failures::Result<Observation> {
    observation(SimulationObservation {
        sequence: step.sequence,
        node_id: step.node_id.clone(),
        service: Some(step.service),
        generation,
        state_ref: refs.state_ref,
        history_ref: refs.history_ref,
        port_event_ref: refs.port_event_ref,
        ambient_effect: false,
        stale_generation_mutation: false,
        resource_bound_bypass: false,
        port_state_machine_violation: false,
        terminal_cleanup_complete: true,
        projection_ref: refs.projection_ref,
    })
}

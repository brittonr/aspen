use molten_core::coordination_delivery::*;

#[derive(Clone, Debug)]
#[octet::sealed_enum]
pub enum Action {
    Request(DeliveryRequest),
    FaultedRequest {
        fault: molten_core::fabric_simulation::SimulationFaultKind,
        request: DeliveryRequest,
    },
    CrashRestart,
}

#[derive(Clone, Debug)]
pub struct Trace {
    pub transitions: Vec<DeliveryTransition>,
    pub state_refs: Vec<String>,
    pub fault_classes: Vec<String>,
    pub final_state: DeliveryState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelFailure {
    StateCodec,
    UnsupportedFault(molten_core::fabric_simulation::SimulationFaultKind),
}

/// A crash-restart action records both a crash and a restart fault class; other actions record at
/// most one.
const MAX_FAULT_CLASSES_PER_ACTION: usize = 2;

// r[impl molten.coordination_delivery.final_validation]
pub fn run(
    manifest: &DeliveryManifest,
    policy: &DeliveryPolicy,
    time_profile: &molten_core::fabric_time::AdmittedTimeProfile,
    initial: DeliveryState,
    actions: &[Action],
) -> Result<Trace, ModelFailure> {
    let mut state = initial;
    let mut transitions = Vec::new();
    let mut state_refs = vec![identify_delivery_state(&state)];
    let mut fault_kinds = Vec::with_capacity(actions.len().saturating_mul(MAX_FAULT_CLASSES_PER_ACTION));
    for action in actions {
        match action {
            Action::Request(request) => {
                apply_simulated_request(manifest, policy, time_profile, request, RequestProgress {
                    state: &mut state,
                    transitions: &mut transitions,
                    state_refs: &mut state_refs,
                });
            }
            Action::FaultedRequest { fault, request } => {
                let mut faulted = request.clone();
                match fault {
                    molten_core::fabric_simulation::SimulationFaultKind::Partition
                    | molten_core::fabric_simulation::SimulationFaultKind::ConsistencyQuorumLoss => {
                        faulted.currentness = DeliveryCurrentness::LocalStale;
                    }
                    molten_core::fabric_simulation::SimulationFaultKind::AuthorityRevocation => {
                        faulted.authority_refs.clear();
                    }
                    molten_core::fabric_simulation::SimulationFaultKind::CapacityExhaustion => {
                        faulted.resource_refs.clear();
                    }
                    molten_core::fabric_simulation::SimulationFaultKind::Duplicate => {}
                    other => {
                        return Err(ModelFailure::UnsupportedFault(*other));
                    }
                }
                apply_simulated_request(manifest, policy, time_profile, &faulted, RequestProgress {
                    state: &mut state,
                    transitions: &mut transitions,
                    state_refs: &mut state_refs,
                });
                if *fault == molten_core::fabric_simulation::SimulationFaultKind::Duplicate {
                    apply_simulated_request(manifest, policy, time_profile, &faulted, RequestProgress {
                        state: &mut state,
                        transitions: &mut transitions,
                        state_refs: &mut state_refs,
                    });
                }
                fault_kinds.push(*fault);
            }
            Action::CrashRestart => {
                let bytes = serde_json::to_vec(&state).map_err(|_| ModelFailure::StateCodec)?;
                state = serde_json::from_slice(&bytes).map_err(|_| ModelFailure::StateCodec)?;
                state_refs.push(identify_delivery_state(&state));
                fault_kinds.push(molten_core::fabric_simulation::SimulationFaultKind::Crash);
                fault_kinds.push(molten_core::fabric_simulation::SimulationFaultKind::Restart);
            }
        }
    }
    let fault_classes = fault_kinds.into_iter().map(|kind| kind.as_str().to_string()).collect();
    Ok(Trace {
        transitions,
        state_refs,
        fault_classes,
        final_state: state,
    })
}

struct RequestProgress<'a> {
    state: &'a mut DeliveryState,
    transitions: &'a mut Vec<DeliveryTransition>,
    state_refs: &'a mut Vec<String>,
}

fn apply_simulated_request(
    manifest: &DeliveryManifest,
    policy: &DeliveryPolicy,
    time_profile: &molten_core::fabric_time::AdmittedTimeProfile,
    request: &DeliveryRequest,
    input: RequestProgress<'_>,
) {
    let RequestProgress {
        state,
        transitions,
        state_refs,
    } = input;
    let transition = plan_delivery_transition(&DeliveryTransitionInput {
        manifest,
        policy,
        time_profile,
        state,
        request,
    });
    *state = transition.next_state.clone();
    state_refs.push(transition.after_state_ref.clone());
    transitions.push(transition);
}

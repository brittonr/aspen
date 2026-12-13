//! The node service state machine, decided by `molten_service_fsm_core::fsm`, with its
//! transition receipt handed to shell callers as an `IOValue`.

pub use molten_service_fsm_core::fsm::Event;
pub use molten_service_fsm_core::fsm::State;

/// A transition decision whose receipt is an `IOValue`.
pub type Transition = molten_service_fsm_core::fsm::Transition<preserves::IOValue>;

pub fn evaluate_transition(state: &State, event: &Event) -> molten_node_host::error::Result<Transition> {
    molten_service_fsm_core::fsm::evaluate_transition(state, event)
        .map_err(molten_node_host::error::Failure::from_kernel)?
        .try_map_value(|value| molten_preserves_shell::iovalue_from_packed(&value))
}

#[cfg(test)]
mod tests;

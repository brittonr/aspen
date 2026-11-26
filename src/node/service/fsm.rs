//! The node service state machine, decided by `molten_service_fsm_core::node_service_fsm`, with its
//! transition receipt handed to shell callers as an `IOValue`.

pub use molten_service_fsm_core::node_service_fsm::Event;
pub use molten_service_fsm_core::node_service_fsm::State;

/// A transition decision whose receipt is an `IOValue`.
pub type Transition = molten_service_fsm_core::node_service_fsm::Transition<preserves::IOValue>;

pub fn evaluate_transition(state: &State, event: &Event) -> crate::error::Result<Transition> {
    molten_service_fsm_core::node_service_fsm::evaluate_transition(state, event)
        .map_err(crate::error::Failure::from_kernel)?
        .try_map_value(|value| crate::preserves_rail::iovalue_from_packed(&value))
}

#[cfg(test)]
#[path = "fsm/tests.rs"]
mod tests;

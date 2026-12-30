//! The sans-I/O protocol core, re-exported from the no_std `molten-protocol-session-core` kernel.
//! Every function reports a kernel refusal as the `Failure` the shell always reported.

pub use molten_protocol_session_core::sansio::model::Event;
pub use molten_protocol_session_core::sansio::model::Facts;
pub use molten_protocol_session_core::sansio::model::Input;
pub use molten_protocol_session_core::sansio::model::ShellDrainDecision;
pub use molten_protocol_session_core::sansio::model::ShellDrainInput;
pub use molten_protocol_session_core::sansio::model::State;
pub use molten_protocol_session_core::sansio::model::Transition;

pub fn evaluate_transition(input: &Input) -> molten_node_host::error::Result<Transition> {
    molten_protocol_session_core::sansio::evaluate_transition(input)
        .map_err(molten_node_host::error::Failure::from_kernel)
}

pub fn drain_shell_outputs_after_gates(input: &ShellDrainInput) -> molten_node_host::error::Result<ShellDrainDecision> {
    molten_protocol_session_core::sansio::drain_shell_outputs_after_gates(input)
        .map_err(molten_node_host::error::Failure::from_kernel)
}

pub fn replay_fixture_value(
    input: &Input,
    transition: &Transition,
    shell_decision: &ShellDrainDecision,
) -> molten_node_host::error::Result<molten_preserves_core::model::PackedValue> {
    molten_protocol_session_core::sansio::replay_fixture_value(input, transition, shell_decision)
        .map_err(molten_node_host::error::Failure::from_kernel)
}

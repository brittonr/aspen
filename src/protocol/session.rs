//! Protocol sessions: the `molten` shell over the no_std `molten-protocol-session-core` kernel.
//!
//! The kernel owns the protocol model over canonical packed values. This module keeps the public
//! `protocol_session` paths: it re-exports the kernel's types, binds the kernel's choreography
//! projection port to Trellis's verified projection (`projection.rs`), converts kernel refusals to
//! `Failure` (`surface.rs`), and carries protocol messages across the remote dataspace
//! (`relay.rs`), which stays a shell binding because the remote dataspace parses protocol messages.

pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalAction;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalBranch;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalState;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalTerminal;
pub use molten_protocol_session_core::conversation::ProtocolBranchOperationInput;
pub use molten_protocol_session_core::conversation::ProtocolEndpoint;
pub use molten_protocol_session_core::conversation::ProtocolEndpointTransitionDecision;
pub use molten_protocol_session_core::conversation::ProtocolEndpointTransitionInput;
pub use molten_protocol_session_core::conversation::ProtocolFacadeGenerationInput;
pub use molten_protocol_session_core::conversation::ProtocolFacadeGenerationReceipt;
pub use molten_protocol_session_core::conversation::ProtocolFacadePayloadAccessDecision;
pub use molten_protocol_session_core::conversation::ProtocolFacadePayloadAccessInput;
pub use molten_protocol_session_core::conversation::ProtocolFacadeTransition;
pub use molten_protocol_session_core::conversation::ProtocolFacadeTransitionInput;
pub use molten_protocol_session_core::conversation::ProtocolInstallReceipt;
pub use molten_protocol_session_core::conversation::ProtocolLocatedPayload;
pub use molten_protocol_session_core::conversation::ProtocolManifest;
pub use molten_protocol_session_core::conversation::ProtocolManifestInput;
pub use molten_protocol_session_core::conversation::ProtocolMessage;
pub use molten_protocol_session_core::conversation::ProtocolMessageInput;
pub use molten_protocol_session_core::conversation::ProtocolOperationReceipt;
pub use molten_protocol_session_core::conversation::ProtocolOperationRun;
pub use molten_protocol_session_core::conversation::ProtocolReceiveInput;
pub use molten_protocol_session_core::conversation::ProtocolSendInput;
pub use molten_protocol_session_core::conversation::ProtocolSessionGate;
pub use molten_protocol_session_core::conversation::ProtocolSessionGateInput;
pub use molten_protocol_session_core::conversation::ProtocolSessionGateReceipt;
pub use molten_protocol_session_core::conversation::ProtocolSessionState;
pub use molten_protocol_session_core::conversation::ProtocolSessionStateInput;
pub use molten_protocol_session_core::conversation::RequestResponseLifecycle;
pub use molten_protocol_session_core::conversation::install_endpoint_refs;
pub use molten_protocol_session_core::conversation::protocol_facade_dependency_boundary_diagnostics;
pub use molten_protocol_session_core::manifest::ProtocolBranchInput;
pub use molten_protocol_session_core::manifest::ProtocolChoiceInput;
pub use molten_protocol_session_core::manifest::ProtocolCommInput;
pub use molten_protocol_session_core::manifest::ProtocolGlobal;
pub use molten_protocol_session_core::manifest::ProtocolPayload;
pub use molten_protocol_session_core::manifest::ProtocolPayloadInput;
pub use molten_protocol_session_core::manifest::ProtocolRegistries;
pub use molten_protocol_session_core::manifest::RegistryEntry;
pub use relay::ProtocolRemoteEnvelopeInput;
pub use relay::protocol_message_remote_envelope_with_evidence;
pub use surface::*;

#[path = "projection.rs"]
mod projection;
#[path = "relay.rs"]
mod relay;
#[path = "surface.rs"]
mod surface;
#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

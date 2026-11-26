// The pure protocol model lives in the no_std `molten-protocol-session-core` kernel. This module
// binds it to `preserves::IOValue`, to Trellis's verified projection (`projection.rs`), and to the
// remote dataspace (`relay.rs`), and keeps the public `protocol_session` paths.
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalAction;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalBranch;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalState;
pub use molten_protocol_session_core::choreography::endpoint::ProtocolLocalTerminal;
pub use molten_protocol_session_core::guard::ProtocolFacadePayloadAccessDecision;
pub use molten_protocol_session_core::guard::ProtocolFacadePayloadAccessInput;
pub use molten_protocol_session_core::guard::ProtocolLocatedPayload;
pub use molten_protocol_session_core::guard::protocol_facade_dependency_boundary_diagnostics;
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

#[path = "projection.rs"]
mod projection;
#[path = "relay.rs"]
mod relay;

/// The shell failure for a protocol kernel refusal: an invalid-harness failure carrying the
/// kernel's diagnostic, exactly as the shell reported it before the kernel existed.
pub(crate) fn protocol_failure(error: molten_protocol_session_core::denial::ProtocolError) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(error.into_message())
}

/// Releases a located payload's ref only to its owner role, for the expected tag, with evidence.
pub fn evaluate_protocol_facade_payload_access(
    input: ProtocolFacadePayloadAccessInput<'_>,
) -> crate::error::Result<ProtocolFacadePayloadAccessDecision> {
    molten_protocol_session_core::guard::evaluate_protocol_facade_payload_access(input).map_err(protocol_failure)
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p010/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p003/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p007/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p011/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p008/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p009/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/protocol/parts/session/p012/body.rs"));

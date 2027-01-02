//! Protocol sessions: the `molten` shell over the no_std `molten-protocol-session-core` kernel.
//!
//! The kernel owns the protocol model over canonical packed values. This module keeps the public
//! `protocol_session` paths: it re-exports the kernel's types, binds the kernel's choreography
//! projection port to Trellis's verified projection (`projection.rs`), converts kernel refusals to
//! `Failure` (`surface.rs`), and carries protocol messages across the remote dataspace
//! (`relay.rs`), which stays a shell binding because the remote dataspace parses protocol messages.

mod endpoint_exports {
    pub use molten_protocol_session_core::choreography::endpoint::LocalAction;
    pub use molten_protocol_session_core::choreography::endpoint::LocalArm;
    pub use molten_protocol_session_core::choreography::endpoint::LocalState;
    pub use molten_protocol_session_core::choreography::endpoint::LocalTerminal;
    pub use molten_protocol_session_core::conversation::BranchOperationInput;
    pub use molten_protocol_session_core::conversation::DialogState;
    pub use molten_protocol_session_core::conversation::DialogStateInput;
    pub use molten_protocol_session_core::conversation::EndpointTransitionDecision;
    pub use molten_protocol_session_core::conversation::EndpointTransitionInput;
    pub use molten_protocol_session_core::conversation::ExchangeManifest;
    pub use molten_protocol_session_core::conversation::ExchangeManifestInput;
    pub use molten_protocol_session_core::conversation::ExchangeMessage;
}

mod facade_exports {
    pub use molten_protocol_session_core::conversation::ExchangeMessageInput;
    pub use molten_protocol_session_core::conversation::FacadeGenerationInput;
    pub use molten_protocol_session_core::conversation::FacadeGenerationReceipt;
    pub use molten_protocol_session_core::conversation::FacadePayloadAccessDecision;
    pub use molten_protocol_session_core::conversation::FacadePayloadAccessInput;
    pub use molten_protocol_session_core::conversation::FacadeStep;
    pub use molten_protocol_session_core::conversation::FacadeStepInput;
    pub use molten_protocol_session_core::conversation::InstallReceipt;
    pub use molten_protocol_session_core::conversation::LifecycleGate;
    pub use molten_protocol_session_core::conversation::LifecycleGateInput;
    pub use molten_protocol_session_core::conversation::LifecycleGateReceipt;
    pub use molten_protocol_session_core::conversation::LocatedPayload;
}

mod lifecycle_exports {
    pub use molten_protocol_session_core::conversation::OperationReceipt;
    pub use molten_protocol_session_core::conversation::OperationRun;
    pub use molten_protocol_session_core::conversation::ReceiveStepInput;
    pub use molten_protocol_session_core::conversation::RequestResponseLifecycle;
    pub use molten_protocol_session_core::conversation::RoleProjection;
    pub use molten_protocol_session_core::conversation::SendStepInput;
    pub use molten_protocol_session_core::conversation::StartDialogInput;
    pub use molten_protocol_session_core::conversation::facade_dependency_boundary_diagnostics;
    pub use molten_protocol_session_core::conversation::install_endpoint_refs;
}

mod manifest_exports {
    pub use molten_protocol_session_core::manifest::BranchInput;
    pub use molten_protocol_session_core::manifest::ChoiceInput;
    pub use molten_protocol_session_core::manifest::CommInput;
    pub use molten_protocol_session_core::manifest::GlobalScript;
    pub use molten_protocol_session_core::manifest::PayloadInput;
    pub use molten_protocol_session_core::manifest::PayloadSpec;
    pub use molten_protocol_session_core::manifest::RegistryEntry;
    pub use molten_protocol_session_core::manifest::SymbolRegistries;
}

pub use relay::ProtocolRemoteEnvelopeInput;
pub use relay::protocol_message_remote_envelope_with_evidence;
pub use surface::*;

pub use self::endpoint_exports::*;
pub use self::facade_exports::*;
pub use self::lifecycle_exports::*;
pub use self::manifest_exports::*;

#[path = "projection.rs"]
mod projection;
#[path = "relay.rs"]
mod relay;
#[path = "surface.rs"]
mod surface;
#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

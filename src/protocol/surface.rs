//! The public protocol-session operations: each calls the kernel, binds the Trellis projection
//! where an install is projected or replayed, and reports a kernel refusal as the `Failure` the
//! shell always reported, through `Failure::from_kernel`.

type Value = molten_preserves_core::model::PackedValue;
type Result<T> = crate::failures::Result<T>;
type Kernel = molten_protocol_session_core::denial::ProtocolError;

fn failure(error: Kernel) -> crate::failures::Failure {
    crate::failures::Failure::from_kernel(error)
}

pub fn protocol_comm_value(input: &super::ProtocolCommInput) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_comm_value(input).map_err(failure)
}

pub fn protocol_global_script_value(steps: &[super::ProtocolCommInput]) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_global_script_value(steps).map_err(failure)
}

pub fn protocol_global_choice_value(input: &super::ProtocolChoiceInput) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_global_choice_value(input).map_err(failure)
}

pub fn protocol_manifest_value(input: &super::ProtocolManifestInput) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_manifest_value(input).map_err(failure)
}

pub fn parse_protocol_manifest(value: &Value) -> Result<super::ProtocolManifest> {
    molten_protocol_session_core::conversation::parse_protocol_manifest(value).map_err(failure)
}

/// Installs a manifest value through Trellis's verified projection.
pub fn install_protocol_manifest_value(value: &Value) -> Result<super::ProtocolInstallReceipt> {
    molten_protocol_session_core::conversation::install_protocol_manifest_value(value, &super::projection::Trellis)
        .map_err(failure)
}

/// Installs a parsed manifest through Trellis's verified projection.
pub fn install_protocol_manifest(manifest: &super::ProtocolManifest) -> Result<super::ProtocolInstallReceipt> {
    molten_protocol_session_core::conversation::install_protocol_manifest(manifest, &super::projection::Trellis)
        .map_err(failure)
}

pub fn protocol_session_state_value(input: &super::ProtocolSessionStateInput) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_session_state_value(input).map_err(failure)
}

pub fn parse_protocol_session_state(value: &Value) -> Result<super::ProtocolSessionState> {
    molten_protocol_session_core::conversation::parse_protocol_session_state(value).map_err(failure)
}

pub fn start_protocol_session(
    install: &super::ProtocolInstallReceipt,
    role: &str,
    session_id: &str,
    authority_refs: Vec<String>,
    resource_refs: Vec<String>,
) -> Result<super::ProtocolSessionState> {
    molten_protocol_session_core::conversation::start_protocol_session(
        install,
        role,
        session_id,
        authority_refs,
        resource_refs,
    )
    .map_err(failure)
}

pub fn protocol_message_value(input: &super::ProtocolMessageInput) -> Result<Value> {
    molten_protocol_session_core::conversation::protocol_message_value(input).map_err(failure)
}

pub fn parse_protocol_message(value: &Value) -> Result<super::ProtocolMessage> {
    molten_protocol_session_core::conversation::parse_protocol_message(value).map_err(failure)
}

pub fn send_protocol_message(input: super::ProtocolSendInput) -> Result<super::ProtocolOperationRun> {
    molten_protocol_session_core::conversation::send_protocol_message(input).map_err(failure)
}

pub fn receive_protocol_message(input: super::ProtocolReceiveInput) -> Result<super::ProtocolOperationRun> {
    molten_protocol_session_core::conversation::receive_protocol_message(input).map_err(failure)
}

pub fn choose_protocol_branch(input: super::ProtocolBranchOperationInput) -> Result<super::ProtocolOperationRun> {
    molten_protocol_session_core::conversation::choose_protocol_branch(input).map_err(failure)
}

pub fn offer_protocol_branch(input: super::ProtocolBranchOperationInput) -> Result<super::ProtocolOperationRun> {
    molten_protocol_session_core::conversation::offer_protocol_branch(input).map_err(failure)
}

pub fn evaluate_protocol_endpoint_transition(
    input: super::ProtocolEndpointTransitionInput<'_>,
) -> Result<super::ProtocolEndpointTransitionDecision> {
    molten_protocol_session_core::conversation::evaluate_protocol_endpoint_transition(input).map_err(failure)
}

pub fn parse_protocol_install_receipt(value: &Value) -> Result<super::ProtocolInstallReceipt> {
    molten_protocol_session_core::conversation::parse_protocol_install_receipt(value).map_err(failure)
}

pub fn parse_protocol_operation_receipt(value: &Value) -> Result<super::ProtocolOperationReceipt> {
    molten_protocol_session_core::conversation::parse_protocol_operation_receipt(value).map_err(failure)
}

/// Gates a session lifecycle, replaying its install through Trellis's verified projection.
pub fn gate_protocol_session_lifecycle(input: super::ProtocolSessionGateInput) -> Result<super::ProtocolSessionGate> {
    molten_protocol_session_core::conversation::gate_protocol_session_lifecycle(input, &super::projection::Trellis)
        .map_err(failure)
}

/// Gates a session lifecycle with the caller's extra diagnostics.
pub fn gate_protocol_session_lifecycle_with_diagnostics(
    input: super::ProtocolSessionGateInput,
    extra_diagnostics: Vec<String>,
) -> Result<super::ProtocolSessionGate> {
    molten_protocol_session_core::conversation::gate_protocol_session_lifecycle_with_diagnostics(
        input,
        extra_diagnostics,
        &super::projection::Trellis,
    )
    .map_err(failure)
}

pub fn parse_protocol_session_gate_receipt(value: &Value) -> Result<super::ProtocolSessionGateReceipt> {
    molten_protocol_session_core::conversation::parse_protocol_session_gate_receipt(value).map_err(failure)
}

pub fn protocol_summary(value: &Value) -> Result<String> {
    molten_protocol_session_core::conversation::protocol_summary(value).map_err(failure)
}

pub fn request_response_manifest_value() -> Result<Value> {
    molten_protocol_session_core::conversation::request_response_manifest_value().map_err(failure)
}

/// The request-response fixture installed through Trellis's verified projection.
pub fn request_response_lifecycle() -> Result<super::RequestResponseLifecycle> {
    molten_protocol_session_core::conversation::request_response_lifecycle(&super::projection::Trellis).map_err(failure)
}

pub fn generate_protocol_facade_receipt(
    input: super::ProtocolFacadeGenerationInput,
) -> Result<super::ProtocolFacadeGenerationReceipt> {
    molten_protocol_session_core::conversation::generate_protocol_facade_receipt(input).map_err(failure)
}

pub fn parse_protocol_facade_generation_receipt(value: &Value) -> Result<super::ProtocolFacadeGenerationReceipt> {
    molten_protocol_session_core::conversation::parse_protocol_facade_generation_receipt(value).map_err(failure)
}

pub fn evaluate_protocol_facade_transition(
    input: super::ProtocolFacadeTransitionInput,
) -> Result<super::ProtocolFacadeTransition> {
    molten_protocol_session_core::conversation::evaluate_protocol_facade_transition(input).map_err(failure)
}

pub fn evaluate_protocol_facade_payload_access(
    input: super::ProtocolFacadePayloadAccessInput<'_>,
) -> Result<super::ProtocolFacadePayloadAccessDecision> {
    molten_protocol_session_core::conversation::evaluate_protocol_facade_payload_access(input).map_err(failure)
}

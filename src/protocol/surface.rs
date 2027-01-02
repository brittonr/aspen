//! The public protocol-session operations: each calls the kernel, binds the Trellis projection
//! where an install is projected or replayed, and reports a kernel refusal as the `Failure` the
//! shell always reported, through `Failure::from_kernel`.

type Value = molten_preserves_core::model::PackedValue;
type Result<T> = crate::failures::Result<T>;
type Kernel = molten_protocol_session_core::denial::KernelError;

fn failure(error: Kernel) -> crate::failures::Failure {
    crate::failures::Failure::from_kernel(error)
}

mod setup_ops {
    use super::*;

    pub fn protocol_comm_value(input: &super::super::CommInput) -> Result<Value> {
        molten_protocol_session_core::conversation::comm_step_value(input).map_err(failure)
    }

    pub fn protocol_global_script_value(steps: &[super::super::CommInput]) -> Result<Value> {
        molten_protocol_session_core::conversation::choreography_script_value(steps).map_err(failure)
    }

    pub fn protocol_global_choice_value(input: &super::super::ChoiceInput) -> Result<Value> {
        molten_protocol_session_core::conversation::choreography_choice_value(input).map_err(failure)
    }

    pub fn protocol_manifest_value(input: &super::super::ExchangeManifestInput) -> Result<Value> {
        molten_protocol_session_core::conversation::exchange_manifest_value(input).map_err(failure)
    }

    pub fn parse_protocol_manifest(value: &Value) -> Result<super::super::ExchangeManifest> {
        molten_protocol_session_core::conversation::parse_exchange_manifest(value).map_err(failure)
    }

    /// Installs a manifest value through Trellis's verified projection.
    pub fn install_protocol_manifest_value(value: &Value) -> Result<super::super::InstallReceipt> {
        molten_protocol_session_core::conversation::install_exchange_manifest_value(
            value,
            &super::super::projection::Trellis,
        )
        .map_err(failure)
    }

    /// Installs a parsed manifest through Trellis's verified projection.
    pub fn install_protocol_manifest(
        manifest: &super::super::ExchangeManifest,
    ) -> Result<super::super::InstallReceipt> {
        molten_protocol_session_core::conversation::install_exchange_manifest(
            manifest,
            &super::super::projection::Trellis,
        )
        .map_err(failure)
    }

    pub fn protocol_session_state_value(input: &super::super::DialogStateInput) -> Result<Value> {
        molten_protocol_session_core::conversation::dialog_state_value(input).map_err(failure)
    }

    pub fn parse_protocol_session_state(value: &Value) -> Result<super::super::DialogState> {
        molten_protocol_session_core::conversation::parse_dialog_state(value).map_err(failure)
    }

    pub fn start_protocol_session(
        install: &super::super::InstallReceipt,
        role: &str,
        session_id: &str,
        authority_refs: Vec<String>,
        resource_refs: Vec<String>,
    ) -> Result<super::super::DialogState> {
        molten_protocol_session_core::conversation::start_dialog(
            install,
            molten_protocol_session_core::conversation::StartDialogInput {
                role,
                session_id,
                authority_refs,
                resource_refs,
            },
        )
        .map_err(failure)
    }
}

mod step_ops {
    use super::*;

    pub fn protocol_message_value(input: &super::super::ExchangeMessageInput) -> Result<Value> {
        molten_protocol_session_core::conversation::exchange_message_value(input).map_err(failure)
    }

    pub fn parse_protocol_message(value: &Value) -> Result<super::super::ExchangeMessage> {
        molten_protocol_session_core::conversation::parse_exchange_message(value).map_err(failure)
    }

    pub fn send_protocol_message(input: super::super::SendStepInput) -> Result<super::super::OperationRun> {
        molten_protocol_session_core::conversation::send_exchange_message(input).map_err(failure)
    }

    pub fn receive_protocol_message(input: super::super::ReceiveStepInput) -> Result<super::super::OperationRun> {
        molten_protocol_session_core::conversation::receive_exchange_message(input).map_err(failure)
    }

    pub fn choose_protocol_branch(input: super::super::BranchOperationInput) -> Result<super::super::OperationRun> {
        molten_protocol_session_core::conversation::choose_branch(input).map_err(failure)
    }

    pub fn offer_protocol_branch(input: super::super::BranchOperationInput) -> Result<super::super::OperationRun> {
        molten_protocol_session_core::conversation::offer_branch(input).map_err(failure)
    }

    pub fn evaluate_protocol_endpoint_transition(
        input: super::super::EndpointTransitionInput<'_>,
    ) -> Result<super::super::EndpointTransitionDecision> {
        molten_protocol_session_core::conversation::evaluate_endpoint_transition(input).map_err(failure)
    }

    pub fn parse_protocol_install_receipt(value: &Value) -> Result<super::super::InstallReceipt> {
        molten_protocol_session_core::conversation::parse_install_receipt(value).map_err(failure)
    }

    pub fn parse_protocol_operation_receipt(value: &Value) -> Result<super::super::OperationReceipt> {
        molten_protocol_session_core::conversation::parse_operation_receipt(value).map_err(failure)
    }
}

mod closing_ops {
    use super::*;

    /// Gates a session lifecycle, replaying its install through Trellis's verified projection.
    pub fn gate_protocol_session_lifecycle(
        input: super::super::LifecycleGateInput,
    ) -> Result<super::super::LifecycleGate> {
        molten_protocol_session_core::conversation::gate_lifecycle(input, &super::super::projection::Trellis)
            .map_err(failure)
    }

    /// Gates a session lifecycle with the caller's extra diagnostics.
    pub fn gate_protocol_session_lifecycle_with_diagnostics(
        input: super::super::LifecycleGateInput,
        extra_diagnostics: Vec<String>,
    ) -> Result<super::super::LifecycleGate> {
        molten_protocol_session_core::conversation::gate_lifecycle_with_diagnostics(
            input,
            extra_diagnostics,
            &super::super::projection::Trellis,
        )
        .map_err(failure)
    }

    pub fn parse_protocol_session_gate_receipt(value: &Value) -> Result<super::super::LifecycleGateReceipt> {
        molten_protocol_session_core::conversation::parse_lifecycle_gate_receipt(value).map_err(failure)
    }

    pub fn protocol_summary(value: &Value) -> Result<String> {
        molten_protocol_session_core::conversation::exchange_summary(value).map_err(failure)
    }

    pub fn request_response_manifest_value() -> Result<Value> {
        molten_protocol_session_core::conversation::request_response_manifest_value().map_err(failure)
    }

    /// The request-response fixture installed through Trellis's verified projection.
    pub fn request_response_lifecycle() -> Result<super::super::RequestResponseLifecycle> {
        molten_protocol_session_core::conversation::request_response_lifecycle(&super::super::projection::Trellis)
            .map_err(failure)
    }

    pub fn generate_protocol_facade_receipt(
        input: super::super::FacadeGenerationInput,
    ) -> Result<super::super::FacadeGenerationReceipt> {
        molten_protocol_session_core::conversation::generate_facade_receipt(input).map_err(failure)
    }

    pub fn parse_protocol_facade_generation_receipt(value: &Value) -> Result<super::super::FacadeGenerationReceipt> {
        molten_protocol_session_core::conversation::parse_facade_generation_receipt(value).map_err(failure)
    }

    pub fn evaluate_protocol_facade_transition(
        input: super::super::FacadeStepInput,
    ) -> Result<super::super::FacadeStep> {
        molten_protocol_session_core::conversation::evaluate_facade_step(input).map_err(failure)
    }

    pub fn evaluate_protocol_facade_payload_access(
        input: super::super::FacadePayloadAccessInput<'_>,
    ) -> Result<super::super::FacadePayloadAccessDecision> {
        molten_protocol_session_core::conversation::evaluate_facade_payload_access(input).map_err(failure)
    }
}

pub use self::closing_ops::*;
pub use self::setup_ops::*;
pub use self::step_ops::*;

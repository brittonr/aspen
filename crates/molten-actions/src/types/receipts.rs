pub type CompoundHandlerProfile = molten_capability_authority_core::actions::CompoundHandlerProfile<super::IoValue>;
pub type DynamicOperationRecord = molten_capability_authority_core::actions::DynamicOperationRecord<super::IoValue>;
pub type HandleCleanupReceipt = molten_capability_authority_core::actions::HandleCleanupReceipt<super::IoValue>;
pub type HandlerProfileAdmissionInput =
    molten_capability_authority_core::actions::HandlerProfileAdmissionInput<super::IoValue>;
pub type HandlerProfileAdmissionReceipt =
    molten_capability_authority_core::actions::HandlerProfileAdmissionReceipt<super::IoValue>;
pub type EffectProfileReplayBinding =
    molten_capability_authority_core::actions::EffectProfileReplayBinding<super::IoValue>;

/// Converts a capability-authority kernel denial into the shell failure it always was: every
/// kernel variant is classified as an invalid-harness denial whose `Display` is the shell's
/// pre-extraction message.
pub fn authority_kernel_failure(
    error: molten_capability_authority_core::denial::KernelError,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::from_kernel(error)
}

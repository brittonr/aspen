pub(super) type IoValue = preserves::IOValue;
pub(super) type PackedValue = molten_preserves_core::model::PackedValue;
pub(super) type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

pub use molten_capability_authority_core::actions::ADAPTER_KIND_BLOB;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_DATASPACE;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_HOSTCALL;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_NETWORK;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_REMOTE_SYNC;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_REPLAY_RECORD;
pub use molten_capability_authority_core::actions::ADAPTER_KIND_STORAGE;
pub use molten_capability_authority_core::actions::ArtifactRetention;
pub use molten_capability_authority_core::actions::CompoundHandlerProfileInput;
pub use molten_capability_authority_core::actions::DeclaredEffect;
pub use molten_capability_authority_core::actions::DynamicOperationRecordInput;
pub use molten_capability_authority_core::actions::EFFECT_DETERMINISM_DETERMINISTIC;
pub use molten_capability_authority_core::actions::EFFECT_DETERMINISM_NONDETERMINISTIC;
pub use molten_capability_authority_core::actions::EFFECT_REPLAY_CLASS_COMPATIBLE;
pub use molten_capability_authority_core::actions::EFFECT_REPLAY_CLASS_RECORD_REQUIRED;
pub use molten_capability_authority_core::actions::EFFECT_REPLAY_CLASS_RECORDED;
pub use molten_capability_authority_core::actions::EFFECT_RESOURCE_CLASS_DEFAULT;
pub use molten_capability_authority_core::actions::EffectBindingReceiptInput;
pub use molten_capability_authority_core::actions::EffectHandleInput;
pub use molten_capability_authority_core::actions::EffectHandleRequest;
pub use molten_capability_authority_core::actions::EffectHandleValidation;
pub use molten_capability_authority_core::actions::EffectManifestInput;
pub use molten_capability_authority_core::actions::EffectProfileReplayBindingInput;
pub use molten_capability_authority_core::actions::EffectRequestInput;
pub use molten_capability_authority_core::actions::EffectResponseInput;
pub use molten_capability_authority_core::actions::EffectScope;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_CHAOS;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_DRY_RUN;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_LOCAL;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_MOCK;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_PRODUCTION;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_PROFILING;
pub use molten_capability_authority_core::actions::HANDLER_PROFILE_REPLAY;
pub use molten_capability_authority_core::actions::HandleAttenuationInput;
pub use molten_capability_authority_core::actions::HandlerBindingInput;
pub use molten_capability_authority_core::actions::HandlerProfileInput;
pub use molten_capability_authority_core::actions::LiveUsability;
pub use molten_capability_authority_core::actions::TRANSFER_ATTENUATED_DELEGATION;
pub use molten_capability_authority_core::actions::TRANSFER_LOCAL_ONLY;
pub use molten_capability_authority_core::actions::TRANSFER_REMOTE_PROXY;
pub use molten_capability_authority_core::actions::unison_effect_compatibility_claim_diagnostics;

pub type EffectManifest = molten_capability_authority_core::actions::EffectManifest<IoValue>;
pub type HandlerProfile = molten_capability_authority_core::actions::HandlerProfile<IoValue>;
pub type EffectRequest = molten_capability_authority_core::actions::EffectRequest<IoValue>;
pub type EffectResponse = molten_capability_authority_core::actions::EffectResponse<IoValue>;
pub type EffectBindingReceipt = molten_capability_authority_core::actions::EffectBindingReceipt<IoValue>;
pub type HandlerBinding = molten_capability_authority_core::actions::HandlerBinding<IoValue>;
pub type EffectHandle = molten_capability_authority_core::actions::EffectHandle<IoValue>;
pub type CompoundHandlerProfile = molten_capability_authority_core::actions::CompoundHandlerProfile<IoValue>;
pub type DynamicOperationRecord = molten_capability_authority_core::actions::DynamicOperationRecord<IoValue>;
pub type HandleCleanupReceipt = molten_capability_authority_core::actions::HandleCleanupReceipt<IoValue>;
pub type HandlerProfileAdmissionInput =
    molten_capability_authority_core::actions::HandlerProfileAdmissionInput<IoValue>;
pub type HandlerProfileAdmissionReceipt =
    molten_capability_authority_core::actions::HandlerProfileAdmissionReceipt<IoValue>;
pub type EffectProfileReplayBinding = molten_capability_authority_core::actions::EffectProfileReplayBinding<IoValue>;

/// Converts a capability-authority kernel denial into the shell failure it always was: every
/// kernel variant is classified as an invalid-harness denial whose `Display` is the shell's
/// pre-extraction message.
pub fn authority_kernel_failure(
    error: molten_capability_authority_core::denial::KernelError,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::from_kernel(error)
}

pub(super) fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(authority_kernel_failure)
}

pub(super) fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

pub(super) fn shell_value(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

/// Builds a record in the kernel and hands it to `IOValue` callers.
pub(super) fn build(record: molten_capability_authority_core::denial::Result<PackedValue>) -> Result<IoValue> {
    shell_value(&kernel(record)?)
}

/// Parses `value` in the kernel; the parsed record keeps the caller's `IOValue`.
pub(super) fn parse<T>(
    value: &IoValue,
    parser: impl FnOnce(&PackedValue) -> molten_capability_authority_core::denial::Result<T>,
) -> Result<T> {
    kernel(parser(&packed(value)?))
}

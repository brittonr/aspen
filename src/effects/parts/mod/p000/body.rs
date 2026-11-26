type IoValue = preserves::IOValue;
type MoltenError = crate::error::Failure;
type Record<T> = preserves::Record<T>;
type Result<T> = crate::error::Result<T>;
type Value<T> = preserves::Value<T>;

const EFFECT_BINDING_RECEIPT_SCHEMA: &str = crate::preserves_rail::EFFECT_BINDING_RECEIPT_SCHEMA;
const EFFECT_COMPOUND_HANDLER_SCHEMA: &str = crate::preserves_rail::EFFECT_COMPOUND_HANDLER_SCHEMA;
const EFFECT_DYNAMIC_OPERATION_SCHEMA: &str = crate::preserves_rail::EFFECT_DYNAMIC_OPERATION_SCHEMA;
const EFFECT_HANDLE_CLEANUP_SCHEMA: &str = crate::preserves_rail::EFFECT_HANDLE_CLEANUP_SCHEMA;
const EFFECT_HANDLE_SCHEMA: &str = crate::preserves_rail::EFFECT_HANDLE_SCHEMA;
const EFFECT_HANDLER_BINDING_SCHEMA: &str = crate::preserves_rail::EFFECT_HANDLER_BINDING_SCHEMA;
const EFFECT_HANDLER_PROFILE_SCHEMA: &str = crate::preserves_rail::EFFECT_HANDLER_PROFILE_SCHEMA;
const EFFECT_MANIFEST_SCHEMA: &str = crate::preserves_rail::EFFECT_MANIFEST_SCHEMA;
const EFFECT_REQUEST_SCHEMA: &str = crate::preserves_rail::EFFECT_REQUEST_SCHEMA;
const EFFECT_RESPONSE_SCHEMA: &str = crate::preserves_rail::EFFECT_RESPONSE_SCHEMA;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    crate::preserves_rail::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

pub use molten_capability_authority_core::effects::ADAPTER_KIND_BLOB;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_DATASPACE;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_HOSTCALL;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_NETWORK;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_REMOTE_SYNC;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_REPLAY_RECORD;
pub use molten_capability_authority_core::effects::ADAPTER_KIND_STORAGE;
pub use molten_capability_authority_core::effects::CompoundHandlerProfileInput;
pub use molten_capability_authority_core::effects::DeclaredEffect;
pub use molten_capability_authority_core::effects::DynamicOperationRecordInput;
pub use molten_capability_authority_core::effects::EFFECT_DETERMINISM_DETERMINISTIC;
pub use molten_capability_authority_core::effects::EFFECT_DETERMINISM_NONDETERMINISTIC;
pub use molten_capability_authority_core::effects::EFFECT_REPLAY_CLASS_COMPATIBLE;
pub use molten_capability_authority_core::effects::EFFECT_REPLAY_CLASS_RECORD_REQUIRED;
pub use molten_capability_authority_core::effects::EFFECT_REPLAY_CLASS_RECORDED;
pub use molten_capability_authority_core::effects::EFFECT_RESOURCE_CLASS_DEFAULT;
pub use molten_capability_authority_core::effects::EffectBindingReceiptInput;
pub use molten_capability_authority_core::effects::EffectHandleInput;
pub use molten_capability_authority_core::effects::EffectHandleRequest;
pub use molten_capability_authority_core::effects::EffectHandleValidation;
pub use molten_capability_authority_core::effects::EffectManifestInput;
pub use molten_capability_authority_core::effects::EffectProfileReplayBindingInput;
pub use molten_capability_authority_core::effects::EffectRequestInput;
pub use molten_capability_authority_core::effects::EffectResponseInput;
pub use molten_capability_authority_core::effects::EffectScope;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_CHAOS;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_DRY_RUN;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_LOCAL;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_MOCK;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_PRODUCTION;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_PROFILING;
pub use molten_capability_authority_core::effects::HANDLER_PROFILE_REPLAY;
pub use molten_capability_authority_core::effects::HandleAttenuationInput;
pub use molten_capability_authority_core::effects::HandlerBindingInput;
pub use molten_capability_authority_core::effects::HandlerProfileInput;
pub use molten_capability_authority_core::effects::TRANSFER_ATTENUATED_DELEGATION;
pub use molten_capability_authority_core::effects::TRANSFER_LOCAL_ONLY;
pub use molten_capability_authority_core::effects::TRANSFER_REMOTE_PROXY;
pub use molten_capability_authority_core::effects::unison_effect_compatibility_claim_diagnostics;

pub type EffectManifest = molten_capability_authority_core::effects::EffectManifest<IoValue>;
pub type HandlerProfile = molten_capability_authority_core::effects::HandlerProfile<IoValue>;
pub type EffectRequest = molten_capability_authority_core::effects::EffectRequest<IoValue>;
pub type EffectResponse = molten_capability_authority_core::effects::EffectResponse<IoValue>;
pub type EffectBindingReceipt = molten_capability_authority_core::effects::EffectBindingReceipt<IoValue>;
pub type HandlerBinding = molten_capability_authority_core::effects::HandlerBinding<IoValue>;
pub type EffectHandle = molten_capability_authority_core::effects::EffectHandle<IoValue>;
pub type CompoundHandlerProfile = molten_capability_authority_core::effects::CompoundHandlerProfile<IoValue>;
pub type DynamicOperationRecord = molten_capability_authority_core::effects::DynamicOperationRecord<IoValue>;
pub type HandleCleanupReceipt = molten_capability_authority_core::effects::HandleCleanupReceipt<IoValue>;
pub type HandlerProfileAdmissionInput = molten_capability_authority_core::effects::HandlerProfileAdmissionInput<IoValue>;
pub type HandlerProfileAdmissionReceipt =
    molten_capability_authority_core::effects::HandlerProfileAdmissionReceipt<IoValue>;
pub type EffectProfileReplayBinding = molten_capability_authority_core::effects::EffectProfileReplayBinding<IoValue>;

fn kernel<T>(result: molten_capability_authority_core::error::Result<T>) -> Result<T> {
    result.map_err(crate::delegation::authority_kernel_failure)
}

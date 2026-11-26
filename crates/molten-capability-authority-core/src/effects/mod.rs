//! Effect manifests, handler profiles and bindings, effect handles, their attenuation and cleanup,
//! handler-profile admission, and effect-profile replay bindings.

mod attenuation;
mod compound;
mod diagnostics;
mod handles;
mod profiles;
mod records;
mod request;
mod vocabulary;

pub use attenuation::validate_expiry_attenuation;
pub use attenuation::validate_handle_validity;
pub use attenuation::validate_operation_subset;
pub use attenuation::validate_scope_narrows;
pub use attenuation::validate_transfer_attenuation;
pub use compound::CompoundHandlerProfile;
pub use compound::CompoundHandlerProfileInput;
pub use compound::DynamicOperationRecord;
pub use compound::DynamicOperationRecordInput;
pub use diagnostics::HandlerProfileCurrentness;
pub use diagnostics::declared_effect_for_request;
pub use diagnostics::effect_profile_replay_binding_diagnostics;
pub use diagnostics::effect_support_diagnostics;
pub use diagnostics::handler_profile_admission_diagnostics;
pub use diagnostics::missing_capability_diagnostics;
pub use diagnostics::unison_effect_compatibility_claim_diagnostics;
pub use handles::EffectHandle;
pub use handles::EffectHandleInput;
pub use handles::EffectHandleRequest;
pub use handles::EffectHandleValidation;
pub use handles::EffectScope;
pub use handles::HandleAttenuationInput;
pub use handles::HandleCleanupReceipt;
pub use handles::HandlerBinding;
pub use handles::HandlerBindingInput;
pub use profiles::EffectProfileReplayBinding;
pub use profiles::EffectProfileReplayBindingInput;
pub use profiles::HandlerProfileAdmissionInput;
pub use profiles::HandlerProfileAdmissionReceipt;
pub use records::DeclaredEffect;
pub use records::EffectBindingReceipt;
pub use records::EffectBindingReceiptInput;
pub use records::EffectManifest;
pub use records::EffectManifestInput;
pub use records::EffectRequest;
pub use records::EffectRequestInput;
pub use records::EffectResponse;
pub use records::EffectResponseInput;
pub use records::HandlerProfile;
pub use records::HandlerProfileInput;
pub use request::validate_parsed_handle_for_request;
pub use vocabulary::require_optional_ref;
pub use vocabulary::require_ref;
pub use vocabulary::validate_decision;
pub use vocabulary::validate_declared_effects;
pub use vocabulary::validate_effect_determinism_class;
pub use vocabulary::validate_effect_id;
pub use vocabulary::validate_effect_profile_integration_kind;
pub use vocabulary::validate_effect_replay_class;
pub use vocabulary::validate_executor_kind;
pub use vocabulary::validate_handler_profile;
pub use vocabulary::validate_non_empty;
pub use vocabulary::validate_operation;
pub use vocabulary::validate_operations;
pub use vocabulary::validate_refs;
pub use vocabulary::validate_resource_class;
pub use vocabulary::validate_scope;
pub use vocabulary::validate_transfer;
pub use vocabulary::validate_unique_refs;

pub const TRANSFER_LOCAL_ONLY: &str = "local-only";
pub const TRANSFER_ATTENUATED_DELEGATION: &str = "attenuated-delegation";
pub const TRANSFER_REMOTE_PROXY: &str = "remote-proxy";

pub const ADAPTER_KIND_DATASPACE: &str = "dataspace";
pub const ADAPTER_KIND_STORAGE: &str = "storage";
pub const ADAPTER_KIND_BLOB: &str = "blob";
pub const ADAPTER_KIND_NETWORK: &str = "network";
pub const ADAPTER_KIND_REMOTE_SYNC: &str = "remote-sync";
pub const ADAPTER_KIND_REPLAY_RECORD: &str = "replay-record";
pub const ADAPTER_KIND_HOSTCALL: &str = "hostcall";

pub const HANDLER_PROFILE_PRODUCTION: &str = "production";
pub const HANDLER_PROFILE_LOCAL: &str = "local";
pub const HANDLER_PROFILE_MOCK: &str = "mock";
pub const HANDLER_PROFILE_CHAOS: &str = "chaos";
pub const HANDLER_PROFILE_PROFILING: &str = "profiling";
pub const HANDLER_PROFILE_DRY_RUN: &str = "dry-run";
pub const HANDLER_PROFILE_REPLAY: &str = "replay";

pub const EFFECT_RESOURCE_CLASS_DEFAULT: &str = "default";
pub const EFFECT_DETERMINISM_DETERMINISTIC: &str = "deterministic";
pub const EFFECT_DETERMINISM_NONDETERMINISTIC: &str = "nondeterministic";
pub const EFFECT_REPLAY_CLASS_RECORDED: &str = "recorded";
pub const EFFECT_REPLAY_CLASS_RECORD_REQUIRED: &str = "record-required";
pub const EFFECT_REPLAY_CLASS_COMPATIBLE: &str = "compatible";

pub const EFFECT_PROFILE_INTEGRATION_REPLAY: &str = "replay";
pub const EFFECT_PROFILE_INTEGRATION_TRANSCRIPT: &str = "transcript";
pub const EFFECT_PROFILE_INTEGRATION_EVAL_CACHE: &str = "eval-cache";
pub const EFFECT_PROFILE_INTEGRATION_JOB_DAG: &str = "job-dag";
pub const EFFECT_PROFILE_INTEGRATION_REMOTE_EXECUTION: &str = "remote-execution";

/// Check names a handler-profile admission receipt records, in receipt order.
pub const HANDLER_PROFILE_ADMISSION_CHECKS: [&str; 7] = [
    "handler-profile-admission-receipt",
    "effect-manifest-bound",
    "handler-profile-bound",
    "operation-schema-bound",
    "resource-bounds-bound",
    "capability-context-bound",
    "unison-prior-art-only",
];
/// Check names an effect-profile replay binding records, in record order.
pub const EFFECT_PROFILE_REPLAY_BINDING_CHECKS: [&str; 4] = [
    "effect-manifest-ref-bound",
    "handler-profile-ref-bound",
    "profile-admission-ref-bound",
    "profile-change-denies-without-compatibility",
];

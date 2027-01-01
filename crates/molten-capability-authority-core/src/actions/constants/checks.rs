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

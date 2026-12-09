//! Effect manifests, handler profiles and bindings, effect handles, their attenuation and cleanup,
//! handler-profile admission, and effect-profile replay bindings.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod codec;
mod findings;
mod model;
mod narrowing;
mod usage;
mod vocabulary;

pub use codec::*;
pub use findings::*;
pub use model::*;
pub use narrowing::*;
pub use usage::*;
pub use vocabulary::*;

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

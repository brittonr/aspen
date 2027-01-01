mod sources {
    pub const ARTIFACT_BINDING_REVISION: &str = "5f3962d7471d1547e044f57daeda72f56621fd52";
    pub const KAMACITE_SEMANTIC_REVISION: &str = "091609d77027c429e5568e4e40a53ba1a874e735";
    pub const ARTIFACT_BINDING_SOURCE: &str = "https://github.com/OnixResearch/onix-artifact.git";
    pub const KAMACITE_SEMANTIC_SOURCE: &str = "https://github.com/OnixResearch/kamacite.git";
}
mod limits {
    pub const IDENTIFIER_MAXIMUM_BYTES: usize = 256;
    pub const SNAPSHOT_BINDING_LIMIT: usize = 1_024;
    pub const ROOT_LIMIT: usize = 4_096;
    pub const EDGE_LIMIT: usize = 16_384;
    pub const REACHABLE_NODE_LIMIT: usize = 16_384;
    pub const PIN_PATH_NODE_LIMIT: usize = 1_024;
    pub const DIAGNOSTIC_LIMIT: usize = 1_024;
    pub const ATTRIBUTION_LIMIT: usize = 16_384;
    pub const ROOT_CLASS_LIMIT: usize = 32;
    pub const RETIREMENT_ISSUE_LIMIT: usize = 1_024;
    pub const SEMANTIC_SURFACE_COUNT: usize = 13;
}
mod root_classes {
    pub const ROOT_CLASS_ACTIVE_EXECUTION: &str = "active-execution";
    pub const ROOT_CLASS_SESSION: &str = "session";
    pub const ROOT_CLASS_TASK: &str = "task";
    pub const ROOT_CLASS_DURABLE_VALUE: &str = "durable-value";
    pub const ROOT_CLASS_QUEUE: &str = "queue";
    pub const ROOT_CLASS_TIMER: &str = "timer";
    pub const ROOT_CLASS_REGISTRY: &str = "registry";
    pub const ROOT_CLASS_EFFECT_HANDLE: &str = "effect-handle";
    pub const ROOT_CLASS_SNAPSHOT: &str = "snapshot";
    pub const ROOT_CLASS_ROLLBACK_RETENTION: &str = "rollback-retention";
    pub const ROOT_CLASS_REMOTE_CACHE: &str = "remote-cache";
    pub const SYSTEM_EXTENSION_LATE_BINDING_PILOT_PROFILE: &str = "sandboxed-component";
}
mod claims {
    use super::root_classes::*;
    pub const REQUIRED_ROOT_CLASSES: [&str; 11] = [
        ROOT_CLASS_ACTIVE_EXECUTION,
        ROOT_CLASS_SESSION,
        ROOT_CLASS_TASK,
        ROOT_CLASS_DURABLE_VALUE,
        ROOT_CLASS_QUEUE,
        ROOT_CLASS_TIMER,
        ROOT_CLASS_REGISTRY,
        ROOT_CLASS_EFFECT_HANDLE,
        ROOT_CLASS_SNAPSHOT,
        ROOT_CLASS_ROLLBACK_RETENTION,
        ROOT_CLASS_REMOTE_CACHE,
    ];

    pub const BINDING_NON_CLAIMS: [&str; 5] = [
        "resolution is not authority",
        "transition planning is not publication",
        "retirement is not retention policy",
        "retirement is not garbage-collection authority",
        "retirement is not deletion authority",
    ];

    pub const SEMANTIC_NON_CLAIMS: [&str; 5] = [
        "identity equality is not behavior correctness",
        "compatibility evidence is directional and context-bounded",
        "semantic identity is not handler authority",
        "semantic identity is not host authorization",
        "semantic identity is not release eligibility",
    ];
}
pub use claims::*;
pub use limits::*;
pub use root_classes::*;
pub use sources::*;

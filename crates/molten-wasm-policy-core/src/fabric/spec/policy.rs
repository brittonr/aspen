pub const MAX_PRESERVES_DEPTH: u64 = 32;
pub const MAX_PRESERVES_NODES: u64 = 4_096;
pub const MAX_CONTAINER_ITEMS: u64 = 4_096;

pub const ALLOWED_IMPORTS: &[&str] = &[
    "aspen:fabric/actor@1.0.0",
    "aspen:fabric/blob@1.0.0",
    "aspen:fabric/dataspace@1.0.0",
    "aspen:fabric/state@1.0.0",
    "aspen:fabric/telemetry@1.0.0",
    "aspen:fabric/time@1.0.0",
];

pub const ALLOWED_EXPORTS: &[&str] = &["invoke"];

pub const REQUIRED_CURRENT_INPUTS: &[&str] = &[
    "policy",
    "basalt-ucan",
    "generation",
    "incarnation",
    "resources",
    "recorded-effect",
    "request-sequence",
    "host-future-deadline",
];

pub const NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-semantic-equivalence",
    "not-authority",
    "not-release-eligibility",
    "not-whole-system-safety",
    "not-build-trust-transfer",
    "not-hardware-side-channel-immunity",
    "not-multihost-production-qualification",
];

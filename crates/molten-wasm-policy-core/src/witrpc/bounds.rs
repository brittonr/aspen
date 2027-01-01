pub const MAX_TELEMETRY_ATTRIBUTES: u32 = 16;
pub const MAX_TELEMETRY_VALUE_BYTES: u64 = 256;

pub const FORBIDDEN_TELEMETRY_KEYS: &[&str] = &[
    "authorization",
    "credential",
    "password",
    "raw_payload",
    "secret",
    "timestamp",
    "token",
    "trace_id",
];

pub const NON_CLAIMS: &[&str] = &[
    "not-protocol-stability",
    "not-semantic-equivalence",
    "not-exactly-once-delivery",
    "not-crash-recovery-proof",
    "not-component-correctness",
    "not-hardware-side-channel-immunity",
    "not-multihost-production-qualification",
];

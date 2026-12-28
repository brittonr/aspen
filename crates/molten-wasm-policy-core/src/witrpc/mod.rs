//! Pure `#![no_std]` planning, admission, denial-receipt, and replayable transcript validation
//! kernel for the Wasmtime 49 typed WIT RPC profile (`molten-fabric-wit-rpc-v1`).
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

pub mod model;
pub mod planning;
pub mod transcript;

pub const PROFILE_ID: &str = "molten-fabric-wit-rpc-v1";
pub const ALPN: &str = "molten/fabric-wit-rpc/1";
pub const MESH_POOL_ALPN: &str = "molten/mesh-pool/2";
pub const STREAM_DISCRIMINATOR: [u8; 4] = *b"MWR1";
pub const PLAN_REF_DOMAIN: &str = "molten.fabric-wit-rpc-plan-ref.v1";
pub const TRANSCRIPT_SCHEMA: &str = "molten.fabric-wit-rpc-transcript.v1";
pub const TRANSCRIPT_REF_DOMAIN: &str = "molten.fabric-wit-rpc-transcript-ref.v1";
pub const DENIAL_RECEIPT_SCHEMA: &str = "molten.fabric-wit-rpc-denial-receipt.v1";
pub const DENIAL_RECEIPT_DOMAIN: &str = "molten.fabric-wit-rpc-denial-receipt-ref.v1";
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

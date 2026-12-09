//! Compiled hard caps and the local default runtime limit profile.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MAX_CONTROL_TICK_MS: u64 = 60_000;
const MAX_LIVE_SEND_ATTEMPTS: u64 = 16;
const MAX_LIVE_TIMEOUT_MS: u64 = 120_000;
const MAX_FRAME_BYTES: u64 = 1_048_576;
const MAX_SESSION_BYTES: u64 = 16_777_216;
const MAX_CHUNK_BYTES: u64 = 8_388_608;
const MAX_RETENTION_SCAN_ITEMS: u64 = 100_000;
const MAX_HARNESS_STEPS: u64 = 10_000;
const MAX_QUEUE_DEPTH: u64 = 4_096;
pub(crate) const DEFAULT_CONTROL_TICK_MS: u64 = 1_000;
const DEFAULT_LIVE_SEND_ATTEMPTS: u64 = 3;
const DEFAULT_LIVE_JOIN_TIMEOUT_MS: u64 = 5_000;
pub(crate) const DEFAULT_LIVE_LISTENER_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_FRAME_BYTES: u64 = 65_536;
pub(crate) const DEFAULT_SESSION_BYTES: u64 = 1_048_576;
const DEFAULT_CHUNK_BYTES: u64 = 262_144;
const DEFAULT_RETENTION_SCAN_ITEMS: u64 = 10_000;
const DEFAULT_HARNESS_STEPS: u64 = 1_000;
const DEFAULT_QUEUE_DEPTH: u64 = 128;

pub fn default_runtime_limit_hard_caps() -> RuntimeLimitHardCaps {
    RuntimeLimitHardCaps {
        control_tick_ms: MAX_CONTROL_TICK_MS,
        live_send_attempts: MAX_LIVE_SEND_ATTEMPTS,
        live_join_timeout_ms: MAX_LIVE_TIMEOUT_MS,
        live_listener_timeout_ms: MAX_LIVE_TIMEOUT_MS,
        frame_bytes: MAX_FRAME_BYTES,
        session_bytes: MAX_SESSION_BYTES,
        chunk_bytes: MAX_CHUNK_BYTES,
        retention_scan_items: MAX_RETENTION_SCAN_ITEMS,
        harness_steps: MAX_HARNESS_STEPS,
        queue_depth: MAX_QUEUE_DEPTH,
    }
}

pub fn default_runtime_limit_profile() -> RuntimeLimitProfile {
    RuntimeLimitProfile {
        profile_name: "local-default".to_string(),
        profile_tier: "local-fixture".to_string(),
        profile_source_ref: None,
        service_tick_ms: DEFAULT_CONTROL_TICK_MS,
        queue_depth: DEFAULT_QUEUE_DEPTH,
        live_send_attempts: DEFAULT_LIVE_SEND_ATTEMPTS,
        live_join_timeout_ms: DEFAULT_LIVE_JOIN_TIMEOUT_MS,
        live_listener_timeout_ms: DEFAULT_LIVE_LISTENER_TIMEOUT_MS,
        frame_bytes: DEFAULT_FRAME_BYTES,
        session_bytes: DEFAULT_SESSION_BYTES,
        chunk_bytes: DEFAULT_CHUNK_BYTES,
        retention_scan_items: DEFAULT_RETENTION_SCAN_ITEMS,
        harness_steps: DEFAULT_HARNESS_STEPS,
    }
}

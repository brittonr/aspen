//! Runtime limit profile, hard-cap, override, and admission DTOs.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeLimitHardCaps {
    pub control_tick_ms: u64,
    pub live_send_attempts: u64,
    pub live_join_timeout_ms: u64,
    pub live_listener_timeout_ms: u64,
    pub frame_bytes: u64,
    pub session_bytes: u64,
    pub chunk_bytes: u64,
    pub retention_scan_items: u64,
    pub harness_steps: u64,
    pub queue_depth: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeLimitProfile {
    pub profile_name: String,
    pub profile_tier: String,
    pub profile_source_ref: Option<String>,
    pub service_tick_ms: u64,
    pub queue_depth: u64,
    pub live_send_attempts: u64,
    pub live_join_timeout_ms: u64,
    pub live_listener_timeout_ms: u64,
    pub frame_bytes: u64,
    pub session_bytes: u64,
    pub chunk_bytes: u64,
    pub retention_scan_items: u64,
    pub harness_steps: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeLimitOverrides {
    pub service_tick_ms: Option<u64>,
    pub queue_depth: Option<u64>,
    pub live_send_attempts: Option<u64>,
    pub live_join_timeout_ms: Option<u64>,
    pub live_listener_timeout_ms: Option<u64>,
    pub frame_bytes: Option<u64>,
    pub session_bytes: Option<u64>,
    pub chunk_bytes: Option<u64>,
    pub retention_scan_items: Option<u64>,
    pub harness_steps: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveRuntimeLimits {
    pub service_tick_ms: u64,
    pub queue_depth: u64,
    pub live_send_attempts: u64,
    pub live_join_timeout_ms: u64,
    pub live_listener_timeout_ms: u64,
    pub frame_bytes: u64,
    pub session_bytes: u64,
    pub chunk_bytes: u64,
    pub retention_scan_items: u64,
    pub harness_steps: u64,
    pub used_default_budget: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RuntimeLimitAdmissionInput<'a> {
    pub profile: &'a RuntimeLimitProfile,
    pub hard_caps: &'a RuntimeLimitHardCaps,
    pub overrides: &'a RuntimeLimitOverrides,
    pub allow_widening_overrides: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeLimitAdmission {
    pub decision: String,
    pub profile_ref: String,
    pub limits: EffectiveRuntimeLimits,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

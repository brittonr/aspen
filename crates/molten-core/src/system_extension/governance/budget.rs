use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MAX_CALLBACK_CONCURRENCY: u64 = 1_024;
const MAX_QUEUED_EVENTS: u64 = 65_536;
const MAX_INFLIGHT_BYTES: u64 = 1_073_741_824;
const MAX_OPEN_STREAMS: u64 = 4_096;
const MAX_TIMERS: u64 = 65_536;
const MAX_EFFECT_REQUESTS: u64 = 65_536;
const MAX_LOGICAL_TICKS: u64 = 1_000_000_000;
const MAX_RESTART_ATTEMPTS: u64 = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OverloadPolicy {
    Reject,
    Delay,
    UpstreamBackpressure,
}

impl OverloadPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reject => "reject",
            Self::Delay => "delay",
            Self::UpstreamBackpressure => "upstream-backpressure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceEnvelope {
    pub max_concurrent_callbacks: u64,
    pub max_queued_events: u64,
    pub max_inflight_bytes: u64,
    pub max_open_streams: u64,
    pub max_timers: u64,
    pub max_effect_requests: u64,
    pub callback_deadline_ticks: u64,
    pub shutdown_grace_ticks: u64,
    pub max_restart_attempts: u64,
    pub overload_policy: OverloadPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceUsage {
    pub concurrent_callbacks: u64,
    pub queued_events: u64,
    pub inflight_bytes: u64,
    pub open_streams: u64,
    pub timers: u64,
    pub effect_requests: u64,
}

impl Default for ResourceUsage {
    fn default() -> Self {
        Self::zero()
    }
}

impl ResourceUsage {
    /// Usage with every counter at zero; the explicit form of the default value.
    pub const fn zero() -> Self {
        Self {
            concurrent_callbacks: 0,
            queued_events: 0,
            inflight_bytes: 0,
            open_streams: 0,
            timers: 0,
            effect_requests: 0,
        }
    }

    pub const fn is_idle(self) -> bool {
        self.concurrent_callbacks == 0
            && self.queued_events == 0
            && self.inflight_bytes == 0
            && self.open_streams == 0
            && self.timers == 0
            && self.effect_requests == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceIssue {
    ZeroLimit(&'static str),
    HardLimitExceeded {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    UsageExceedsEnvelope {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    CounterOverflow(&'static str),
    CounterUnderflow(&'static str),
}

pub fn validate_resource_envelope(envelope: &ResourceEnvelope) -> Vec<ResourceIssue> {
    let mut issues = Vec::new();
    for (field, actual, maximum) in [
        ("max-concurrent-callbacks", envelope.max_concurrent_callbacks, MAX_CALLBACK_CONCURRENCY),
        ("max-inflight-bytes", envelope.max_inflight_bytes, MAX_INFLIGHT_BYTES),
        ("max-effect-requests", envelope.max_effect_requests, MAX_EFFECT_REQUESTS),
        ("callback-deadline-ticks", envelope.callback_deadline_ticks, MAX_LOGICAL_TICKS),
        ("shutdown-grace-ticks", envelope.shutdown_grace_ticks, MAX_LOGICAL_TICKS),
    ] {
        validate_positive_limit(field, crate::shared::U64Bound { actual, maximum }, &mut issues);
    }
    for (field, actual, maximum) in [
        ("max-queued-events", envelope.max_queued_events, MAX_QUEUED_EVENTS),
        ("max-open-streams", envelope.max_open_streams, MAX_OPEN_STREAMS),
        ("max-timers", envelope.max_timers, MAX_TIMERS),
        ("max-restart-attempts", envelope.max_restart_attempts, MAX_RESTART_ATTEMPTS),
    ] {
        validate_limit(field, crate::shared::U64Bound { actual, maximum }, &mut issues);
    }
    debug_assert!(envelope.max_concurrent_callbacks > 0 || !issues.is_empty());
    debug_assert!(envelope.max_inflight_bytes <= MAX_INFLIGHT_BYTES || !issues.is_empty());
    issues
}

pub fn validate_resource_usage(envelope: &ResourceEnvelope, usage: ResourceUsage) -> Vec<ResourceIssue> {
    let mut issues = Vec::new();
    for (field, actual, maximum) in [
        ("concurrent-callbacks", usage.concurrent_callbacks, envelope.max_concurrent_callbacks),
        ("queued-events", usage.queued_events, envelope.max_queued_events),
        ("inflight-bytes", usage.inflight_bytes, envelope.max_inflight_bytes),
        ("open-streams", usage.open_streams, envelope.max_open_streams),
        ("timers", usage.timers, envelope.max_timers),
        ("effect-requests", usage.effect_requests, envelope.max_effect_requests),
    ] {
        validate_usage(field, crate::shared::U64Bound { actual, maximum }, &mut issues);
    }
    issues
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionDecision {
    Schedule,
    Queue,
    Reject,
    Backpressure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceAdmissionPlan {
    pub decision: AdmissionDecision,
    pub next_usage: ResourceUsage,
}

// r[impl molten.system_extension.backpressure]
pub fn plan_resource_admission(
    envelope: &ResourceEnvelope,
    usage: ResourceUsage,
    accounted_bytes: u64,
) -> Result<ResourceAdmissionPlan, Vec<ResourceIssue>> {
    let mut issues = validate_resource_usage(envelope, usage);
    let next_bytes = match usage.inflight_bytes.checked_add(accounted_bytes) {
        Some(value) => value,
        None => {
            issues.push(ResourceIssue::CounterOverflow("inflight-bytes"));
            usage.inflight_bytes
        }
    };
    if next_bytes > envelope.max_inflight_bytes {
        issues.push(ResourceIssue::UsageExceedsEnvelope {
            field: "inflight-bytes",
            actual: next_bytes,
            maximum: envelope.max_inflight_bytes,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(next_bytes <= envelope.max_inflight_bytes);
    debug_assert!(usage.concurrent_callbacks <= envelope.max_concurrent_callbacks);

    if usage.concurrent_callbacks < envelope.max_concurrent_callbacks {
        let next_callbacks = usage
            .concurrent_callbacks
            .checked_add(1)
            .ok_or_else(|| vec![ResourceIssue::CounterOverflow("concurrent-callbacks")])?;
        return Ok(ResourceAdmissionPlan {
            decision: AdmissionDecision::Schedule,
            next_usage: ResourceUsage {
                concurrent_callbacks: next_callbacks,
                inflight_bytes: next_bytes,
                ..usage
            },
        });
    }

    match envelope.overload_policy {
        OverloadPolicy::Reject => Ok(ResourceAdmissionPlan {
            decision: AdmissionDecision::Reject,
            next_usage: usage,
        }),
        OverloadPolicy::UpstreamBackpressure => Ok(ResourceAdmissionPlan {
            decision: AdmissionDecision::Backpressure,
            next_usage: usage,
        }),
        OverloadPolicy::Delay if usage.queued_events < envelope.max_queued_events => {
            let next_queue = usage
                .queued_events
                .checked_add(1)
                .ok_or_else(|| vec![ResourceIssue::CounterOverflow("queued-events")])?;
            Ok(ResourceAdmissionPlan {
                decision: AdmissionDecision::Queue,
                next_usage: ResourceUsage {
                    queued_events: next_queue,
                    inflight_bytes: next_bytes,
                    ..usage
                },
            })
        }
        OverloadPolicy::Delay => Ok(ResourceAdmissionPlan {
            decision: AdmissionDecision::Reject,
            next_usage: usage,
        }),
    }
}

fn validate_positive_limit(
    field: &'static str,
    bound: crate::shared::U64Bound,
    issues: &mut impl VecSink<ResourceIssue>,
) {
    if bound.actual == 0 {
        issues.push_item(ResourceIssue::ZeroLimit(field));
    }
    validate_limit(field, bound, issues);
}

fn validate_limit(field: &'static str, bound: crate::shared::U64Bound, issues: &mut impl VecSink<ResourceIssue>) {
    if bound.actual > bound.maximum {
        issues.push_item(ResourceIssue::HardLimitExceeded {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        });
    }
}

fn validate_usage(field: &'static str, bound: crate::shared::U64Bound, issues: &mut impl VecSink<ResourceIssue>) {
    if bound.actual > bound.maximum {
        issues.push_item(ResourceIssue::UsageExceedsEnvelope {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        });
    }
}

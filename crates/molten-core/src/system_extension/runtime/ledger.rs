#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub fn reserve_effect_requests(
    envelope: &super::ResourceEnvelope,
    usage: super::ResourceUsage,
    effect_count: u64,
) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let next_effects = usage
        .effect_requests
        .checked_add(effect_count)
        .ok_or_else(|| vec![super::ResourceIssue::CounterOverflow("effect-requests")])?;
    if next_effects > envelope.max_effect_requests {
        return Err(vec![super::ResourceIssue::UsageExceedsEnvelope {
            field: "effect-requests",
            actual: next_effects,
            maximum: envelope.max_effect_requests,
        }]);
    }
    Ok(super::ResourceUsage {
        effect_requests: next_effects,
        ..usage
    })
}

pub fn release_effect_requests(
    usage: super::ResourceUsage,
    effect_count: u64,
) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let effect_requests = usage
        .effect_requests
        .checked_sub(effect_count)
        .ok_or_else(|| vec![super::ResourceIssue::CounterUnderflow("effect-requests")])?;
    Ok(super::ResourceUsage {
        effect_requests,
        ..usage
    })
}

/// Accounted bytes and effect count released when a callback completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallbackResourceRelease {
    pub accounted_bytes: u64,
    pub effect_count: u64,
}

pub fn release_callback_resources(
    usage: super::ResourceUsage,
    release: CallbackResourceRelease,
) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let concurrent_callbacks = usage
        .concurrent_callbacks
        .checked_sub(1)
        .ok_or_else(|| vec![super::ResourceIssue::CounterUnderflow("concurrent-callbacks")])?;
    let inflight_bytes = usage
        .inflight_bytes
        .checked_sub(release.accounted_bytes)
        .ok_or_else(|| vec![super::ResourceIssue::CounterUnderflow("inflight-bytes")])?;
    let effect_requests = usage
        .effect_requests
        .checked_sub(release.effect_count)
        .ok_or_else(|| vec![super::ResourceIssue::CounterUnderflow("effect-requests")])?;
    debug_assert!(concurrent_callbacks < usage.concurrent_callbacks);
    debug_assert!(inflight_bytes <= usage.inflight_bytes);
    Ok(super::ResourceUsage {
        concurrent_callbacks,
        inflight_bytes,
        effect_requests,
        ..usage
    })
}

pub fn reserve_stream(
    envelope: &super::ResourceEnvelope,
    usage: super::ResourceUsage,
) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let open_streams = reserve_counter("open-streams", crate::shared::U64Bound {
        actual: usage.open_streams,
        maximum: envelope.max_open_streams,
    })?;
    Ok(super::ResourceUsage { open_streams, ..usage })
}

pub fn release_stream(usage: super::ResourceUsage) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let open_streams = release_counter("open-streams", usage.open_streams)?;
    Ok(super::ResourceUsage { open_streams, ..usage })
}

pub fn reserve_timer(
    envelope: &super::ResourceEnvelope,
    usage: super::ResourceUsage,
) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let timers = reserve_counter("timers", crate::shared::U64Bound {
        actual: usage.timers,
        maximum: envelope.max_timers,
    })?;
    Ok(super::ResourceUsage { timers, ..usage })
}

pub fn release_timer(usage: super::ResourceUsage) -> Result<super::ResourceUsage, Vec<super::ResourceIssue>> {
    let timers = release_counter("timers", usage.timers)?;
    Ok(super::ResourceUsage { timers, ..usage })
}

fn reserve_counter(field: &'static str, bound: crate::shared::U64Bound) -> Result<u64, Vec<super::ResourceIssue>> {
    let next = bound.actual.checked_add(1).ok_or_else(|| vec![super::ResourceIssue::CounterOverflow(field)])?;
    if next > bound.maximum {
        return Err(vec![super::ResourceIssue::UsageExceedsEnvelope {
            field,
            actual: next,
            maximum: bound.maximum,
        }]);
    }
    Ok(next)
}

fn release_counter(field: &'static str, actual: u64) -> Result<u64, Vec<super::ResourceIssue>> {
    actual.checked_sub(1).ok_or_else(|| vec![super::ResourceIssue::CounterUnderflow(field)])
}

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const EBPF_WINDOW_SCHEMA: &str = "onixos.bpf-observation.window.v1";

// r[impl linux_ebpf_observability.profile]
// r[impl linux_ebpf_observability.confidentiality]
pub fn validate_ebpf_profile(
    profile: &super::super::ObservationProfile,
    adapter: &EbpfProfile,
) -> Result<(), EbpfIssue> {
    validate_ebpf_binding(&adapter.binding)?;
    if adapter.max_records == 0 || adapter.max_records > 65536 {
        return Err(EbpfIssue::Bounds);
    }
    if adapter.max_bytes == 0
        || adapter.max_bytes > 4 * 1024 * 1024
        || adapter.max_bytes as u64 > profile.bounds.max_queued_bytes
    {
        return Err(EbpfIssue::Bounds);
    }
    if adapter.max_streams == 0 || adapter.max_streams > 4096 {
        return Err(EbpfIssue::Bounds);
    }
    if adapter.window_ticks == 0 || adapter.freshness_ticks == 0 {
        return Err(EbpfIssue::Bounds);
    }
    if !super::super::validate_observation_profile(profile).is_empty()
        || adapter.mappings.len() > profile.bounds.max_descriptors
        || adapter.mappings.len() > profile.bounds.max_series
    {
        return Err(EbpfIssue::Canonical);
    }
    if adapter
        .mappings
        .iter()
        .any(|mapping| !super::super::validate_metric_descriptor(profile, &mapping.descriptor).is_empty())
    {
        return Err(EbpfIssue::Canonical);
    }
    if adapter.mappings.is_empty() || adapter.mappings.len() > 6 {
        return Err(EbpfIssue::Mapping);
    }
    let signals: alloc::collections::BTreeSet<_> = adapter.mappings.iter().map(|mapping| mapping.signal).collect();
    let descriptors: alloc::collections::BTreeSet<_> =
        adapter.mappings.iter().map(|mapping| &mapping.descriptor.descriptor_ref).collect();
    if signals.len() != adapter.mappings.len()
        || descriptors.len() != adapter.mappings.len()
        || adapter.mappings.iter().any(|mapping| {
            mapping.descriptor.aggregation != super::super::MetricAggregation::Sum
                || !mapping.descriptor.allowed_label_names.is_empty()
        })
    {
        return Err(EbpfIssue::Mapping);
    }
    debug_assert_eq!(signals.len(), adapter.mappings.len());
    debug_assert!(adapter.window_ticks > 0 && adapter.freshness_ticks > 0);
    Ok(())
}

pub fn validate_ebpf_binding(binding: &EbpfBinding) -> Result<(), EbpfIssue> {
    if !crate::fabric::valid_fabric_token(&binding.machine) || binding.machine.len() > 256 {
        return Err(EbpfIssue::Binding);
    }
    if !crate::fabric::valid_fabric_token(&binding.generation)
        || binding.generation.len() > 256
        || binding.schema != EBPF_WINDOW_SCHEMA
    {
        return Err(EbpfIssue::Binding);
    }
    if !crate::shared::is_prefixed_blake3_hex(&binding.pack, crate::shared::DigestPrefix("onix:blake3:bpf-pack:"))
        || !crate::shared::is_prefixed_blake3_hex(
            &binding.kernel,
            crate::shared::DigestPrefix("onix:blake3:kernel-build:"),
        )
    {
        return Err(EbpfIssue::Binding);
    }
    let refs = [
        &binding.program,
        &binding.object,
        &binding.btf,
        &binding.scope,
        &binding.accounting,
        &binding.adapter,
    ];
    if refs.iter().any(|value| !crate::fabric::valid_blake3_ref(value)) {
        return Err(EbpfIssue::Binding);
    }
    debug_assert_eq!(binding.schema, EBPF_WINDOW_SCHEMA);
    debug_assert!(!binding.machine.is_empty() && !binding.generation.is_empty());
    Ok(())
}

/// Epoch and observation clock ticks for admitting an eBPF observation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbpfWindowClock {
    pub epoch: u64,
    pub now: u64,
}

// r[impl linux_ebpf_observability.admission]
pub fn admit_ebpf_window(
    adapter: &EbpfProfile,
    window: &EbpfWindow,
    clock: EbpfWindowClock,
) -> Result<bool, EbpfIssue> {
    super::validate_binding(adapter, window)?;
    super::validate_window(adapter, window, clock.now)?;
    if window.generation == 0 || window.generation != clock.epoch {
        return Err(EbpfIssue::Binding);
    }
    super::aggregate(adapter, window)?;
    super::accounting_complete(window)
}

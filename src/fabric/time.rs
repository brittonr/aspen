pub use molten_fabric_time::*;

impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_time::TimeHostDescriptor
    for crate::system_extension::Dispatcher<E>
{
    fn service_id(&self) -> &str {
        &self.manifest().manifest().service_id
    }

    fn generation(&self) -> u64 {
        self.state().generation.get()
    }

    fn max_timers(&self) -> u64 {
        self.manifest().manifest().resources.max_timers
    }

    fn max_runnables(&self) -> u64 {
        self.manifest().manifest().resources.max_queued_events
    }

    fn max_concurrency(&self) -> u64 {
        self.manifest().manifest().resources.max_concurrent_callbacks
    }

    fn max_entropy_request_bytes(&self) -> u64 {
        self.manifest().manifest().resources.max_inflight_bytes
    }

    fn capability_refs(&self) -> &[String] {
        &self.manifest().manifest().capability_refs
    }

    fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
        self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn live_profile() -> super::Profile {
        super::admit_profile(&super::TimeProfileDescriptor {
            schema: super::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
            profile_id: "test-live".to_string(),
            profile_ref: "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            kind: super::TimeProfileKind::Live,
            supported_domains: super::REQUIRED_TIME_DOMAINS.to_vec(),
            max_duration_ticks: 128,
            max_uncertainty_ticks: 128,
            max_timers: 128,
            max_runnables: 128,
            max_entropy_request_bytes: 128,
            max_entropy_total_bytes: 1_024,
            max_scheduler_concurrency: 4,
            max_scheduler_queue_depth: 8,
            fairness_bound_turns: None,
            scheduler_policy: super::SchedulerPolicy {
                ordering: super::SchedulerOrdering::Fifo,
                replay: super::SchedulerReplayPolicy::RecordedChoiceRequired,
                overload: super::SchedulerOverloadPolicy::Reject,
            },
            evidence_mode: super::TimeEvidenceMode::Aggregate,
            non_claims: super::REQUIRED_TIME_NON_CLAIMS.to_vec(),
        })
        .expect("live profile")
    }
}

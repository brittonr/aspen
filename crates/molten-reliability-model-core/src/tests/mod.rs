mod fault;
mod mechanism;
mod properties;
mod register;
mod retry;
mod support;

/// The exported admission caps are exactly the bounds `admit` applies.
mod caps {
    // r[verify molten.testing.live_reliability_import_bounds]
    #[test]
    fn admission_accepts_each_exported_limit_and_denies_one_more() {
        let mut at_caps = super::support::register();
        at_caps.evidence.max_events = crate::profile::MAX_EVIDENCE_EVENTS;
        at_caps.evidence.max_bytes = crate::profile::MAX_EVIDENCE_BYTES;
        at_caps.recovery.timeout_ms = crate::profile::MAX_RECOVERY_TIMEOUT_MS;
        assert!(crate::profile::admit(&at_caps, super::support::content_ref).is_ok());

        let mut events = at_caps.clone();
        events.evidence.max_events += 1;
        assert_eq!(crate::profile::admit(&events, super::support::content_ref), Err(crate::profile::Issue::Bounds));
        let mut bytes = at_caps.clone();
        bytes.evidence.max_bytes += 1;
        assert_eq!(crate::profile::admit(&bytes, super::support::content_ref), Err(crate::profile::Issue::Bounds));
        let mut recovery = at_caps.clone();
        recovery.recovery.timeout_ms += 1;
        assert_eq!(crate::profile::admit(&recovery, super::support::content_ref), Err(crate::profile::Issue::Recovery));
        let mut endpoints = at_caps;
        endpoints.endpoints =
            (0..=crate::profile::MAX_ENDPOINTS).map(|index| alloc::format!("e{index}:7180")).collect();
        assert_eq!(crate::profile::admit(&endpoints, super::support::content_ref), Err(crate::profile::Issue::Clients));
    }
}

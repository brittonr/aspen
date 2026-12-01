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

/// The snapshot catch-up restart's heal deadline: only that restart may declare an outage as long
/// as its fault phase.
mod whole_fault_phase {
    fn endpoints() -> alloc::collections::BTreeSet<alloc::string::String> {
        ["a", "b", "c"].map(alloc::string::String::from).into_iter().collect()
    }

    /// The cohort's catch-up selection (`config/live-reliability/cohort-campaign.ncl`) with the
    /// given heal deadline, as a catch-up restart or as a plain one.
    fn restart(heal_deadline_ms: u64, snapshot_catch_up: bool) -> crate::fault::Profile {
        crate::fault::Profile {
            fault: crate::fault::Mechanism::ProcessRestart {
                endpoint: "a".into(),
                down_ms: 5_000,
                snapshot_catch_up,
            },
            heal_deadline_ms,
            recovery_deadline_ms: 60_000,
            stable_membership_ms: 500,
            final_read_deadline_ms: 30_000,
        }
    }

    // r[verify molten.consensus.live_catch_up_heal_deadline]
    #[test]
    fn only_a_catch_up_restart_may_declare_a_heal_deadline_beyond_the_generic_bound() {
        let three = endpoints();
        let cap = crate::fault::MAX_CATCH_UP_HEAL_DEADLINE_MS;
        let unbounded = Err(crate::fault::Issue::InvalidFaultBound);
        for heal_deadline_ms in [620_000, cap] {
            assert_eq!(crate::fault::admit(&restart(heal_deadline_ms, true), &three), Ok(()), "{heal_deadline_ms}");
            assert_eq!(crate::fault::admit(&restart(heal_deadline_ms, false), &three), unbounded, "{heal_deadline_ms}");
        }
        assert_eq!(crate::fault::admit(&restart(crate::fault::MAX_FAULT_BOUND_MS, false), &three), Ok(()));
        assert_eq!(crate::fault::admit(&restart(cap + 1, true), &three), unbounded);
    }

    // r[verify molten.consensus.live_catch_up_heal_deadline]
    #[test]
    fn a_catch_up_restart_keeps_every_other_bound() {
        let three = endpoints();
        let cap = crate::fault::MAX_CATCH_UP_HEAL_DEADLINE_MS;
        let unbounded = Err(crate::fault::Issue::InvalidFaultBound);
        let mut recovery = restart(cap, true);
        recovery.recovery_deadline_ms = crate::fault::MAX_FAULT_BOUND_MS + 1;
        assert_eq!(crate::fault::admit(&recovery, &three), unbounded);
        let mut final_read = restart(cap, true);
        final_read.final_read_deadline_ms = crate::fault::MAX_FAULT_BOUND_MS + 1;
        assert_eq!(crate::fault::admit(&final_read, &three), unbounded);
        let over = Err(crate::fault::Issue::FaultDurationExceedsHealDeadline);
        assert_eq!(crate::fault::admit(&restart(4_999, true), &three), over);
        let mut outside = restart(cap, true);
        outside.fault = crate::fault::Mechanism::ProcessRestart {
            endpoint: "z".into(),
            down_ms: 5_000,
            snapshot_catch_up: true,
        };
        assert_eq!(crate::fault::admit(&outside, &three), Err(crate::fault::Issue::UnknownFaultEndpoint));
    }

    // r[verify molten.consensus.live_catch_up_heal_deadline]
    #[test]
    fn a_catch_up_restart_holds_its_member_within_the_generic_bound() {
        let three = endpoints();
        let hold = |down_ms| {
            let mut profile = restart(crate::fault::MAX_CATCH_UP_HEAL_DEADLINE_MS, true);
            profile.fault = crate::fault::Mechanism::ProcessRestart {
                endpoint: "a".into(),
                down_ms,
                snapshot_catch_up: true,
            };
            crate::fault::admit(&profile, &three)
        };
        assert_eq!(hold(crate::fault::MAX_FAULT_BOUND_MS), Ok(()));
        assert_eq!(hold(crate::fault::MAX_FAULT_BOUND_MS + 1), Err(crate::fault::Issue::InvalidFaultBound));
        assert_eq!(crate::fault::Issue::CatchUpBelowSnapshotThreshold.as_str(), "catch-up-below-snapshot-threshold");
    }

    #[test]
    fn catch_up_is_carried_by_a_process_restart_only_and_omitted_when_false() {
        let plain = serde_json::json!({"kind":"process-restart","endpoint":"a","down_ms":5});
        let parsed: crate::fault::Mechanism = serde_json::from_value(plain.clone()).expect("plain restart");
        assert!(!parsed.is_snapshot_catch_up());
        assert_eq!(serde_json::to_value(&parsed).expect("rendered"), plain);
        let catch_up =
            serde_json::json!({"kind":"process-restart","endpoint":"a","down_ms":5,"snapshot_catch_up":true});
        let parsed: crate::fault::Mechanism = serde_json::from_value(catch_up.clone()).expect("catch-up restart");
        assert!(parsed.is_snapshot_catch_up());
        assert_eq!(serde_json::to_value(&parsed).expect("rendered"), catch_up);
        for kind in ["vm-reboot", "vm-power-loss"] {
            let outage = serde_json::json!({"kind":kind,"endpoint":"a","down_ms":5,"snapshot_catch_up":true});
            assert!(serde_json::from_value::<crate::fault::Mechanism>(outage).is_err(), "{kind}");
        }
    }
}

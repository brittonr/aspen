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
        let mut plain = restart(crate::fault::MAX_FAULT_BOUND_MS, false);
        plain.fault = crate::fault::Mechanism::ProcessRestart {
            endpoint: "a".into(),
            down_ms: crate::fault::MAX_FAULT_BOUND_MS + 1,
            snapshot_catch_up: false,
        };
        assert_eq!(crate::fault::admit(&plain, &three), Err(crate::fault::Issue::InvalidFaultBound));
    }

    fn operation(
        phase: crate::generator::Phase,
        function: crate::generator::Function,
    ) -> crate::generator::PlannedOperation {
        crate::generator::PlannedOperation {
            id: "op".into(),
            process: "client".into(),
            function,
            value: crate::generator::Value::Null,
            endpoint: "a".into(),
            phase,
            object_key: "key".into(),
        }
    }

    /// `fault_writes` fault-phase writes among control-phase writes, fault-phase reads and final
    /// (control-phase) reads, none of which a down member misses as log entries.
    fn plan(fault_writes: u64) -> crate::generator::OperationPlan {
        let [fault, control] = [crate::generator::Phase::Fault, crate::generator::Phase::Control];
        let [write, read] = [crate::generator::Function::Write, crate::generator::Function::Read];
        let mut operations: alloc::vec::Vec<_> = (0..fault_writes).map(|_| operation(fault, write)).collect();
        operations.extend((0..64).map(|_| operation(control, write)));
        operations.extend((0..64).map(|_| operation(fault, read)));
        operations.extend((0..3).map(|_| operation(control, read)));
        crate::generator::OperationPlan {
            schema: "synthetic".into(),
            generator_ref: "synthetic".into(),
            adapter_ref: "synthetic".into(),
            model_ref: "synthetic".into(),
            outcome_ref: "synthetic".into(),
            seed: 0,
            choices: alloc::vec::Vec::new(),
            operations,
        }
    }

    // r[verify molten.consensus.live_catch_up_heal_deadline]
    #[test]
    fn only_writes_a_down_member_misses_count_against_the_snapshot_threshold() {
        let threshold = crate::fault::SNAPSHOT_THRESHOLD_ENTRIES;
        let catch_up = crate::fault::Mechanism::ProcessRestart {
            endpoint: "a".into(),
            down_ms: 5_000,
            snapshot_catch_up: true,
        };
        assert_eq!(crate::fault::catch_up_writes(&plan(threshold + 1)), threshold + 1);
        assert_eq!(crate::fault::admit_plan(&catch_up, &plan(threshold + 1)), Ok(()));
        let below = Err(crate::fault::Issue::CatchUpBelowSnapshotThreshold);
        assert_eq!(crate::fault::admit_plan(&catch_up, &plan(threshold)), below);
        let plain = crate::fault::Mechanism::ProcessRestart {
            endpoint: "a".into(),
            down_ms: 5_000,
            snapshot_catch_up: false,
        };
        assert_eq!(crate::fault::admit_plan(&plain, &plan(0)), Ok(()));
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

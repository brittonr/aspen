//! Closed crash-fault matrix regressions.

fn endpoints() -> alloc::collections::BTreeSet<alloc::string::String> {
    ["a", "b", "c"].map(alloc::string::String::from).into_iter().collect()
}

// r[verify molten.consensus.live_fault_profile]
#[test]
fn partition_requires_exact_disjoint_complete_cohort() {
    let endpoints = endpoints();
    let mut profile = crate::fault::Profile {
        fault: crate::fault::Mechanism::TemporaryPartition {
            left: alloc::vec!["a".into()],
            right: alloc::vec!["b".into(), "c".into()],
            duration_ms: 10,
        },
        heal_deadline_ms: 100,
        recovery_deadline_ms: 100,
        stable_membership_ms: 10,
        final_read_deadline_ms: 10,
    };
    assert_eq!(crate::fault::admit(&profile, &endpoints), Ok(()));
    profile.fault = crate::fault::Mechanism::TemporaryPartition {
        left: alloc::vec!["a".into()],
        right: alloc::vec!["b".into()],
        duration_ms: 10,
    };
    assert_eq!(crate::fault::admit(&profile, &endpoints), Err(crate::fault::Issue::IncompletePartitionCohort));
    profile.fault = crate::fault::Mechanism::TemporaryPartition {
        left: alloc::vec!["a".into()],
        right: alloc::vec!["a".into(), "c".into()],
        duration_ms: 10,
    };
    assert_eq!(crate::fault::admit(&profile, &endpoints), Err(crate::fault::Issue::InvalidPartitionSides));
}

// r[verify molten.consensus.live_fault_profile]
#[test]
fn disruptive_duration_must_fit_heal_deadline() {
    let endpoints = endpoints();
    let mut profile = crate::fault::Profile {
        fault: crate::fault::Mechanism::NoFault,
        heal_deadline_ms: 10,
        recovery_deadline_ms: 100,
        stable_membership_ms: 10,
        final_read_deadline_ms: 10,
    };
    assert_eq!(crate::fault::admit(&profile, &endpoints), Ok(()));
    for duration_ms in [profile.heal_deadline_ms, profile.heal_deadline_ms + 1] {
        let expected = if duration_ms <= profile.heal_deadline_ms {
            Ok(())
        } else {
            Err(crate::fault::Issue::FaultDurationExceedsHealDeadline)
        };
        for fault in [
            crate::fault::Mechanism::ProcessRestart {
                endpoint: "a".into(),
                down_ms: duration_ms,
                snapshot_catch_up: false,
            },
            crate::fault::Mechanism::TemporaryPartition {
                left: alloc::vec!["a".into()],
                right: alloc::vec!["b".into(), "c".into()],
                duration_ms,
            },
        ] {
            profile.fault = fault;
            assert_eq!(crate::fault::admit(&profile, &endpoints), expected, "{:?}", profile.fault);
        }
    }
}

#[test]
fn cohort_bounds_unknown_endpoints_and_typed_issue_names_fail_closed() {
    let profile = crate::fault::Profile {
        fault: crate::fault::Mechanism::ProcessRestart {
            endpoint: "z".into(),
            down_ms: 5,
            snapshot_catch_up: false,
        },
        heal_deadline_ms: 10,
        recovery_deadline_ms: 100,
        stable_membership_ms: 10,
        final_read_deadline_ms: 10,
    };
    assert_eq!(crate::fault::admit(&profile, &endpoints()), Err(crate::fault::Issue::UnknownFaultEndpoint));
    let two: alloc::collections::BTreeSet<alloc::string::String> =
        ["a", "b"].map(alloc::string::String::from).into_iter().collect();
    assert_eq!(crate::fault::admit(&profile, &two), Err(crate::fault::Issue::InvalidEndpointCohort));
    let mut unstable = profile.clone();
    unstable.fault = crate::fault::Mechanism::NoFault;
    unstable.stable_membership_ms = 101;
    assert_eq!(crate::fault::admit(&unstable, &endpoints()), Err(crate::fault::Issue::UnstableRecoveryBound));
    let mut unbounded = unstable;
    unbounded.final_read_deadline_ms = 0;
    assert_eq!(crate::fault::admit(&unbounded, &endpoints()), Err(crate::fault::Issue::InvalidFaultBound));
    assert_eq!(crate::fault::Issue::IncompletePartitionCohort.as_str(), "incomplete-partition-cohort");
    assert_eq!(std::string::ToString::to_string(&crate::fault::Issue::InvalidFaultBound), "invalid-fault-bound");
}

// r[verify molten.testing.live_reliability_claim_boundary]
#[test]
fn unsupported_faults_do_not_deserialize_into_supported_profile() {
    for kind in ["clock", "durability", "byzantine", "queue", "lock", "transaction"] {
        assert!(serde_json::from_value::<crate::fault::Mechanism>(serde_json::json!({"kind":kind})).is_err());
    }
}

fn cohort(names: &[&str]) -> alloc::collections::BTreeSet<alloc::string::String> {
    names.iter().map(|name| alloc::string::String::from(*name)).collect()
}

fn majority(stopped: &[&str], down_ms: u64) -> crate::fault::Profile {
    crate::fault::Profile {
        fault: crate::fault::Mechanism::MajorityStop {
            endpoints: stopped.iter().map(|name| alloc::string::String::from(*name)).collect(),
            down_ms,
        },
        heal_deadline_ms: 100,
        recovery_deadline_ms: 100,
        stable_membership_ms: 10,
        final_read_deadline_ms: 10,
    }
}

// r[verify molten.consensus.live_fault_profile]
#[test]
fn majority_stop_requires_a_strict_majority_that_leaves_a_survivor() {
    let three = endpoints();
    assert_eq!(crate::fault::admit(&majority(&["a", "b"], 100), &three), Ok(()));
    let invalid = Err(crate::fault::Issue::InvalidMajoritySet);
    let invalid_sets: [&[&str]; 4] = [&["a", "b", "c"], &["a"], &[], &["a", "a"]];
    for stopped in invalid_sets {
        assert_eq!(crate::fault::admit(&majority(stopped, 10), &three), invalid, "{stopped:?}");
    }
    let unknown = Err(crate::fault::Issue::UnknownFaultEndpoint);
    assert_eq!(crate::fault::admit(&majority(&["a", "z"], 10), &three), unknown);
    let five = cohort(&["a", "b", "c", "d", "e"]);
    assert_eq!(crate::fault::admit(&majority(&["a", "b", "c"], 10), &five), Ok(()));
    assert_eq!(crate::fault::admit(&majority(&["a", "b"], 10), &five), invalid);
    assert_eq!(crate::fault::admit(&majority(&["a", "b", "c", "d", "e"], 10), &five), invalid);
    assert_eq!(crate::fault::Issue::InvalidMajoritySet.as_str(), "invalid-majority-set");
}

// r[verify molten.consensus.live_fault_profile]
#[test]
fn majority_stop_duration_fits_the_generic_heal_bound() {
    let three = endpoints();
    let over = Err(crate::fault::Issue::FaultDurationExceedsHealDeadline);
    assert_eq!(crate::fault::admit(&majority(&["a", "b"], 101), &three), over);
    let unbounded = Err(crate::fault::Issue::InvalidFaultBound);
    assert_eq!(crate::fault::admit(&majority(&["a", "b"], 0), &three), unbounded);
    let mut long = majority(&["a", "b"], 10);
    long.heal_deadline_ms = crate::fault::MAX_FAULT_BOUND_MS;
    assert_eq!(crate::fault::admit(&long, &three), Ok(()));
    long.heal_deadline_ms = crate::fault::MAX_FAULT_BOUND_MS + 1;
    assert_eq!(crate::fault::admit(&long, &three), unbounded);
}

fn vm_reboot(endpoint: alloc::string::String, down_ms: u64) -> crate::fault::Mechanism {
    crate::fault::Mechanism::VmReboot { endpoint, down_ms }
}

fn vm_power_loss(endpoint: alloc::string::String, down_ms: u64) -> crate::fault::Mechanism {
    crate::fault::Mechanism::VmPowerLoss { endpoint, down_ms }
}

// r[verify molten.consensus.live_fault_profile]
#[test]
fn vm_outage_heal_deadline_may_reach_the_reboot_cap() {
    let three = endpoints();
    let outages: [fn(alloc::string::String, u64) -> crate::fault::Mechanism; 2] = [vm_reboot, vm_power_loss];
    for outage in outages {
        let mut profile = crate::fault::Profile {
            fault: outage("b".into(), 300_000),
            heal_deadline_ms: crate::fault::MAX_REBOOT_HEAL_DEADLINE_MS,
            recovery_deadline_ms: 100,
            stable_membership_ms: 10,
            final_read_deadline_ms: 10,
        };
        assert_eq!(crate::fault::admit(&profile, &three), Ok(()), "{:?}", profile.fault);
        let unbounded = Err(crate::fault::Issue::InvalidFaultBound);
        profile.heal_deadline_ms = crate::fault::MAX_REBOOT_HEAL_DEADLINE_MS + 1;
        assert_eq!(crate::fault::admit(&profile, &three), unbounded);
        profile.heal_deadline_ms = 200_000;
        let over = Err(crate::fault::Issue::FaultDurationExceedsHealDeadline);
        assert_eq!(crate::fault::admit(&profile, &three), over);
        profile.heal_deadline_ms = 300_000;
        profile.recovery_deadline_ms = crate::fault::MAX_FAULT_BOUND_MS + 1;
        assert_eq!(crate::fault::admit(&profile, &three), unbounded);
        profile.recovery_deadline_ms = 100;
        let mut restart = profile.clone();
        restart.fault = crate::fault::Mechanism::ProcessRestart {
            endpoint: "b".into(),
            down_ms: 10,
            snapshot_catch_up: false,
        };
        assert_eq!(crate::fault::admit(&restart, &three), unbounded);
        profile.fault = outage("z".into(), 10);
        assert_eq!(crate::fault::admit(&profile, &three), Err(crate::fault::Issue::UnknownFaultEndpoint));
    }
}

#[test]
fn new_mechanisms_use_kebab_case_kind_names() {
    let stop = serde_json::json!({"kind":"majority-stop","endpoints":["a","b"],"down_ms":5});
    let stop: crate::fault::Mechanism = serde_json::from_value(stop).expect("majority-stop");
    assert!(matches!(stop, crate::fault::Mechanism::MajorityStop { down_ms: 5, .. }));
    let reboot = serde_json::json!({"kind":"vm-reboot","endpoint":"a","down_ms":5});
    let reboot: crate::fault::Mechanism = serde_json::from_value(reboot).expect("vm-reboot");
    assert!(matches!(reboot, crate::fault::Mechanism::VmReboot { down_ms: 5, .. }));
    let power = serde_json::json!({"kind":"vm-power-loss","endpoint":"a","down_ms":5});
    let power: crate::fault::Mechanism = serde_json::from_value(power).expect("vm-power-loss");
    assert!(matches!(power, crate::fault::Mechanism::VmPowerLoss { down_ms: 5, .. }));
    let rendered = serde_json::to_value(crate::fault::Mechanism::VmPowerLoss {
        endpoint: "a".into(),
        down_ms: 5,
    })
    .expect("rendered");
    assert_eq!(rendered["kind"], "vm-power-loss");
    for kind in ["host-reboot", "vm_reboot", "vm_power_loss"] {
        let legacy = serde_json::json!({"kind":kind,"endpoint":"a","down_ms":5});
        assert!(serde_json::from_value::<crate::fault::Mechanism>(legacy).is_err(), "{kind}");
    }
    let extra = serde_json::json!({"kind":"vm-reboot","endpoint":"a","down_ms":5,"side":"left"});
    assert!(serde_json::from_value::<crate::fault::Mechanism>(extra).is_err());
}

struct DiskLossSpec<'a> {
    endpoint: &'a str,
    down_ms: u64,
    heal_deadline_ms: u64,
}

fn disk_loss(spec: DiskLossSpec<'_>) -> crate::fault::Profile {
    crate::fault::Profile {
        fault: crate::fault::Mechanism::DiskLoss {
            endpoint: spec.endpoint.into(),
            down_ms: spec.down_ms,
        },
        heal_deadline_ms: spec.heal_deadline_ms,
        recovery_deadline_ms: 100,
        stable_membership_ms: 10,
        final_read_deadline_ms: 10,
    }
}

// r[verify molten.consensus.live_disk_loss_fault]
#[test]
fn disk_loss_of_one_cohort_member_is_admitted_within_the_generic_bounds() {
    let three = endpoints();
    let cap = crate::fault::MAX_FAULT_BOUND_MS;
    let reboot_cap = crate::fault::MAX_REBOOT_HEAL_DEADLINE_MS;
    let unknown = Err(crate::fault::Issue::UnknownFaultEndpoint);
    let over = Err(crate::fault::Issue::FaultDurationExceedsHealDeadline);
    let unbounded = Err(crate::fault::Issue::InvalidFaultBound);
    // A disk loss earns neither the reboot cap nor the catch-up cap.
    for (endpoint, down_ms, heal_deadline_ms, expected) in [
        ("b", 100, 100, Ok(())),
        ("b", cap, cap, Ok(())),
        ("z", 10, 100, unknown),
        ("b", 101, 100, over),
        ("b", 0, 100, unbounded),
        ("b", 10, cap + 1, unbounded),
        ("b", 10, reboot_cap, unbounded),
    ] {
        assert_eq!(
            crate::fault::admit(
                &disk_loss(DiskLossSpec {
                    endpoint,
                    down_ms,
                    heal_deadline_ms
                }),
                &three
            ),
            expected
        );
    }
}

// r[verify molten.consensus.live_disk_loss_fault]
#[test]
fn disk_loss_names_one_member_under_its_own_kind() {
    let lost = serde_json::json!({"kind":"disk-loss","endpoint":"a","down_ms":5});
    let lost: crate::fault::Mechanism = serde_json::from_value(lost).expect("disk-loss");
    assert_eq!(lost, crate::fault::Mechanism::DiskLoss {
        endpoint: "a".into(),
        down_ms: 5
    });
    assert_eq!(serde_json::to_value(&lost).expect("rendered")["kind"], "disk-loss");
    for malformed in [
        serde_json::json!({"kind":"disk-loss","endpoints":["a","b"],"down_ms":5}),
        serde_json::json!({"kind":"disk-loss","endpoint":"a","down_ms":5,"snapshot_catch_up":true}),
        serde_json::json!({"kind":"disk-loss","endpoint":"a"}),
        serde_json::json!({"kind":"disk_loss","endpoint":"a","down_ms":5}),
    ] {
        assert!(serde_json::from_value::<crate::fault::Mechanism>(malformed.clone()).is_err(), "{malformed}");
    }
}

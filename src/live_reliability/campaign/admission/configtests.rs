//! Campaign config admission and the exact root scripts it can render.

fn no_fault() -> super::super::config::Scenario {
    super::super::config::Scenario::Workload {
        fault: super::super::admission::testsupport::fault(crate::live_reliability::fault::Mechanism::NoFault, 10_000),
    }
}

fn denial(mutate: impl FnOnce(&mut super::super::config::Selection)) -> Option<String> {
    let mut config = super::super::admission::testsupport::config(no_fault());
    mutate(&mut config);
    super::super::config::admit(config).err().map(|denial| denial.0)
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn a_selection_is_admitted_only_in_denial_mode_for_a_declared_environment_and_revision() {
    assert!(super::super::config::admit(super::super::admission::testsupport::config(no_fault())).is_ok());
    assert_eq!(denial(|c| c.production_admission = "admitted".into()).as_deref(), Some("denial-mode-required"));
    assert_eq!(denial(|c| c.environment = "production".into()).as_deref(), Some("environment"));
    assert_eq!(denial(|c| c.aspen_rev = "7d1cbbb9f".into()).as_deref(), Some("aspen-rev"));
    assert_eq!(denial(|c| c.schema = "molten.live-cohort-campaign.v0".into()).as_deref(), Some("schema"));
    assert_eq!(denial(|c| c.molten = "/run/../bin/molten".into()).as_deref(), Some("molten-path"));
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn guests_vms_and_endpoints_must_be_distinct_routed_and_shell_safe() {
    assert_eq!(denial(|c| c.hosts.truncate(2)).as_deref(), Some("voter-count"));
    assert_eq!(denial(|c| c.hosts[0].ssh = "admin@172.16.0.10".into()).as_deref(), Some("ssh-target"));
    assert_eq!(denial(|c| c.hosts[0].unit = "molten;reboot.service".into()).as_deref(), Some("unit"));
    assert_eq!(
        denial(|c| c.hosts[0].endpoint = "172.16.9.10:7500".into()).as_deref(),
        Some("endpoint-not-bound-to-peer-address")
    );
    assert_eq!(
        denial(|c| c.hosts[0].endpoint = "172.16.0.10:7400".into()).as_deref(),
        Some("endpoint-not-bound-to-peer-address")
    );
    assert_eq!(denial(|c| c.controller_address = "172.16.0.10".into()).as_deref(), Some("controller-is-member"));
    assert_eq!(denial(|c| c.hosts[1].vm = c.hosts[0].vm.clone()).as_deref(), Some("duplicate-vm"));
    assert_eq!(denial(|c| c.hosts[0].vm.ssh = c.hosts[0].ssh.clone()).as_deref(), Some("vm-host-ssh-target"));
    assert_eq!(denial(|c| c.hosts[0].vm.unit = "cloud hypervisor.service".into()).as_deref(), Some("vm-unit"));
    assert_eq!(denial(|c| c.hosts[1].node = c.hosts[0].node.clone()).as_deref(), Some("duplicate-host"));
    assert_eq!(denial(|c| c.peer_ports = vec![7400, 7400]).as_deref(), Some("peer-ports"));
    assert_eq!(denial(|c| c.hosts[0].peer_address = "127.0.0.1".into()).as_deref(), Some("peer-address"));
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn five_guest_cohorts_are_admitted_and_their_endpoints_must_be_the_profile_endpoints() {
    let mut config = super::super::admission::testsupport::config(no_fault());
    for (index, physical) in [(3, "aspen1"), (4, "aspen3")] {
        let mut host = config.hosts[1].clone();
        let address = format!("172.16.{index}.10");
        host.node = super::super::admission::testsupport::node(&address);
        (host.ssh, host.endpoint) =
            (format!("root@{address}"), super::super::admission::testsupport::endpoint(&address));
        host.peer_address = address;
        host.authority_root = format!("/run/molten-controller/authority/{physical}-{index}");
        host.vm.unit = format!("cloud-hypervisor-molten-{physical}-{index}.service");
        config.hosts.push(host);
    }
    let mismatched = config.clone();
    assert_eq!(
        super::super::config::admit(mismatched).err().map(|d| d.0).as_deref(),
        Some("profile-endpoints-differ-from-hosts")
    );
    config.profile.endpoints = config.hosts.iter().map(|host| host.endpoint.clone()).collect();
    assert!(super::super::config::admit(config).is_ok());
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn scenario_inputs_are_admitted_against_the_cohort() {
    let unknown = crate::live_reliability::fault::Mechanism::VmPowerLoss {
        endpoint: "172.16.7.10:7500".into(),
        down_ms: 5,
    };
    let scenario = super::super::config::Scenario::Workload {
        fault: super::super::admission::testsupport::fault(unknown, 10_000),
    };
    assert!(
        super::super::config::admit(super::super::admission::testsupport::config(scenario))
            .is_err_and(|d| d.0.starts_with("fault:"))
    );
    let replay = |member: &str| super::super::config::Scenario::StaleEpochReplay { member: member.into() };
    assert!(
        super::super::config::admit(super::super::admission::testsupport::config(replay(
            &super::super::admission::testsupport::node("172.16.0.10")
        )))
        .is_ok()
    );
    assert_eq!(
        super::super::config::admit(super::super::admission::testsupport::config(replay("node-x")))
            .err()
            .map(|d| d.0)
            .as_deref(),
        Some("replay-member")
    );
}

fn restart(snapshot_catch_up: bool) -> crate::live_reliability::fault::Mechanism {
    crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: super::super::admission::testsupport::endpoints()[0].clone(),
        down_ms: 5_000,
        snapshot_catch_up,
    }
}

/// A one-hour heal deadline over the given workload, as a catch-up or a plain restart.
fn whole_fault_phase(register: crate::live_reliability::profile::Register, snapshot_catch_up: bool) -> Option<String> {
    let mut config = super::super::admission::testsupport::config(super::super::config::Scenario::Workload {
        fault: super::super::admission::testsupport::fault(restart(snapshot_catch_up), 3_600_000),
    });
    config.profile = register;
    super::super::config::admit(config).err().map(|denial| denial.0)
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn a_whole_fault_phase_heal_deadline_is_admitted_for_the_catch_up_restart_only() {
    assert_eq!(whole_fault_phase(super::super::admission::testsupport::long_register(15), true), None);
    let unbounded = Some("fault:invalid-fault-bound".to_owned());
    assert_eq!(whole_fault_phase(super::super::admission::testsupport::long_register(15), false), unbounded);
    let legacy = serde_json::json!({"kind":"workload","snapshot_catch_up":true,
        "fault":super::super::admission::testsupport::fault(restart(false), 10_000)});
    assert!(serde_json::from_value::<super::super::config::Scenario>(legacy).is_err());
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn a_catch_up_restart_needs_more_fault_phase_writes_than_the_snapshot_threshold() {
    let plan = |register| {
        let admitted = crate::live_reliability::profile::admit(&register).expect("admitted register");
        crate::live_reliability::generator::generate(&admitted).expect("plan")
    };
    let writes =
        crate::live_reliability::fault::catch_up_writes(&plan(super::super::admission::testsupport::long_register(15)));
    assert!(writes > crate::live_reliability::fault::SNAPSHOT_THRESHOLD_ENTRIES, "{writes}");
    let short = Some("fault:catch-up-below-snapshot-threshold".to_owned());
    for register in [
        super::super::admission::testsupport::register(),
        super::super::admission::testsupport::long_register(1),
    ] {
        assert_eq!(whole_fault_phase(register.clone(), true), short);
        let mut plain = super::super::admission::testsupport::config(super::super::config::Scenario::Workload {
            fault: super::super::admission::testsupport::fault(restart(false), 10_000),
        });
        plain.profile = register;
        assert!(super::super::config::admit(plain).is_ok());
    }
}

fn guest() -> (super::super::config::Selection, super::super::config::Host) {
    let config = super::super::admission::testsupport::config(no_fault());
    let host = config.hosts[1].clone();
    (config, host)
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn partition_and_vm_power_scripts_touch_only_the_fault_table_and_the_guest_unit() {
    let (config, host) = guest();
    let apply = super::super::actions::Action::PartitionApply {
        drops: vec!["172.16.0.10".into(), "172.16.2.10".into()],
    };
    assert_eq!(
        apply.script(&config, &host),
        "nft create table inet molten-fault && nft add chain inet molten-fault in '{ type filter hook input priority \
         -10; policy accept; }' && nft add chain inet molten-fault out '{ type filter hook output priority -10; policy \
         accept; }' && nft add rule inet molten-fault in ip saddr { 172.16.0.10, 172.16.2.10 } udp dport { 7400, 7600 } \
         counter drop && nft add rule inet molten-fault out ip daddr { 172.16.0.10, 172.16.2.10 } udp dport { 7400, \
         7600 } counter drop"
    );
    assert!(!apply.is_on_vm_host());
    let kill = super::super::actions::Action::VmKill;
    assert!(kill.is_on_vm_host());
    assert_eq!(
        kill.script(&config, &host),
        "systemctl kill -s SIGKILL cloud-hypervisor-molten-aspen1.service \
         && systemctl stop cloud-hypervisor-molten-aspen1.service"
    );
    let crash = super::super::actions::Action::KillStop;
    assert!(!crash.is_on_vm_host());
    assert!(crash.script(&config, &host).starts_with("systemctl kill -s SIGKILL molten-coordination.service"));
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn readiness_payloads_travel_base16_and_counters_sum_every_rule() {
    let (config, host) = guest();
    let descriptor = b"{\"x\":\"'; reboot; '\"}".to_vec();
    let script = super::super::actions::Action::VerifyReadiness { descriptor }.script(&config, &host);
    assert!(!script.contains("reboot;"), "{script}");
    assert!(script.contains("7B2278223A22273B207265626F6F743B2027227D"), "{script}");
    let listing = "chain in { counter packets 4 bytes 240 drop }\nchain out { counter packets 3 bytes 180 drop }";
    assert_eq!(super::super::actions::dropped(listing), (7, 420));
    assert_eq!(super::super::actions::dropped("table inet molten-fault {}"), (0, 0));
}

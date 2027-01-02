//! Shared campaign test material: a three-guest config on per-host routed subnets, the readiness
//! hook that answers with independently signed fixture probes, and an in-memory checker report.

#![cfg(test)]

pub(in super::super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

/// Guests on three per-host subnets; the controller on a host address reached by static routes.
pub(in super::super) const GUESTS: [(&str, &str, &str); 3] = [
    ("172.16.0.10", "britton-desktop", "192.168.1.252"),
    ("172.16.1.10", "aspen1", "192.168.1.239"),
    ("172.16.2.10", "aspen3", "192.168.1.132"),
];

pub(in super::super) fn endpoint(address: &str) -> String {
    format!("{address}:7500")
}

/// The readiness fixture names each node `node-<endpoint>`.
pub(in super::super) fn node(address: &str) -> String {
    format!("node-{}", endpoint(address))
}

pub(in super::super) fn endpoints() -> Vec<String> {
    GUESTS.iter().map(|(address, ..)| endpoint(address)).collect()
}

pub(in super::super) fn register() -> crate::live_reliability::profile::Register {
    serde_json::from_value(serde_json::json!({"schema":"molten.live-register-profile.v1","group":"group",
        "service":"registry","keys":["key"],"initial_value":null,"values":[1,2,3],
        "generator_ref":reference("generator"),"adapter_ref":reference("adapter"),"model_ref":reference("model"),
        "outcome_ref":reference("outcome"),"seed":11,"read_weight":1,"write_weight":1,"clients":["client-0"],
        "endpoints":endpoints(),"concurrency":1,"operations":9,"control_operations":3,"consistency_model":"register",
        "recovery":{"timeout_ms":30_000,"stable_membership_observations":2,"require_all_endpoint_reads":true},
        "evidence":{"max_attempts_per_operation":1,"max_events":64,"max_uncertain":9,"max_bytes":1_048_576,
        "checker_states":100,"checker_branches":100,"checker_memo_bytes":4_096,"checker_reductions":10}}))
    .expect("register profile")
}

/// A 3,072-operation plan; with `write_weight` 15 its fault phase writes more than the snapshot
/// threshold.
pub(in super::super) fn long_register(write_weight: u32) -> crate::live_reliability::profile::Register {
    let mut register = register();
    (register.operations, register.control_operations, register.read_weight, register.write_weight) =
        (3_072, 256, 1, write_weight);
    register.evidence.max_events = 2 * 3_072;
    register.evidence.max_uncertain = 64;
    register
}

pub(in super::super) fn fault(
    fault: crate::live_reliability::fault::Mechanism,
    heal_deadline_ms: u64,
) -> crate::live_reliability::fault::Profile {
    crate::live_reliability::fault::Profile {
        fault,
        heal_deadline_ms,
        recovery_deadline_ms: 10_000,
        stable_membership_ms: 100,
        final_read_deadline_ms: 5_000,
    }
}

pub(in super::super) fn config(scenario: super::super::config::Scenario) -> super::super::config::Selection {
    let hosts = GUESTS
        .iter()
        .map(|(address, physical, host_address)| super::super::config::Host {
            node: node(address),
            ssh: format!("root@{address}"),
            peer_address: (*address).into(),
            endpoint: endpoint(address),
            unit: "molten-coordination.service".into(),
            service_user: "molten".into(),
            state_root: "/var/lib/molten".into(),
            authority_root: format!("/run/molten-controller/authority/{physical}"),
            readiness_admission: "/run/molten-artifacts/authority/readiness-admission.json".into(),
            vm: super::super::config::Vm {
                host: (*physical).into(),
                ssh: format!("root@{host_address}"),
                unit: format!("cloud-hypervisor-molten-{physical}.service"),
            },
        })
        .collect();
    let identities = crate::live_reliability::intake::OPERATOR_IDENTITIES
        .iter()
        .map(|key| {
            (
                (*key).to_owned(),
                if *key == "artifact" {
                    reference("molten executable")
                } else {
                    reference(key)
                },
            )
        })
        .collect();
    debug_assert_eq!(GUESTS.len(), 3);
    debug_assert!(!crate::live_reliability::intake::OPERATOR_IDENTITIES.is_empty());
    super::super::config::Selection {
        schema: super::super::config::SCHEMA.into(),
        run_id: "cohort-campaign-test".into(),
        environment: "onix-home-lan-3vm-v1".into(),
        aspen_rev: "7d1cbbb9f0000000000000000000000000000000".into(),
        production_admission: super::super::DENIAL_MODE.into(),
        cohort_run_id: "molten-raft-cohort-onix-home-lan-3vm-v1".into(),
        controller_address: "192.168.1.252".into(),
        source_binding_ref: reference("source-binding"),
        build_ref: "/nix/store/molten-startup-source-binding".into(),
        product_executable: reference("molten executable"),
        molten: "/run/current-system/sw/bin/molten".into(),
        client_key: "/run/molten-controller/client.key".into(),
        peer_ports: vec![7400, 7600],
        profile: register(),
        hosts,
        checker_id: "chaoscontrol-native".into(),
        checker: crate::live_reliability::checker::Admitted {
            executable: "/nix/store/semantic-history-contract/bin/semantic-history-contract".into(),
            executable_blake3: reference("checker image"),
            checker_ref: reference("checker image"),
            timeout_ms: 20_000,
            max_bytes: 1_048_576,
        },
        identities,
        timing: super::super::config::Timing {
            request_deadline_ms: 2_000,
            probe_interval_ms: 250,
            reboot_return_ms: 60_000,
        },
        scenario,
    }
}

pub(in super::super) fn admitted(scenario: super::super::config::Scenario) -> super::super::config::Admitted {
    super::super::config::admit(config(scenario)).expect("admitted campaign config")
}

/// Answers readiness actions with independently signed fixture probes; the model answers the rest.
pub(in super::super) fn readiness_hook() -> super::super::simulated::Hook {
    Box::new(|host, action| {
        let (expected, verified) = crate::live_reliability::evidenceproof::tests::fixture(&host.endpoint);
        let document = match action {
            super::super::actions::Action::ReadinessAdmission => {
                serde_json::json!({"probe_public_key":expected.probe_public_key,"state":expected.state})
            }
            super::super::actions::Action::VerifyReadiness { .. } => serde_json::to_value(&verified).expect("verified"),
            _ => return None,
        };
        Some(super::super::simulated::output(0, super::super::simulated::CommandStreams {
            stdout: &document.to_string(),
            stderr: "",
        }))
    })
}

/// The pinned checker's report for a valid history, computed in memory; no executable is mocked.
pub(in super::super) struct ValidChecker;

impl super::super::ports::Checker for ValidChecker {
    fn check(&self, history: &serde_json::Value) -> Result<serde_json::Value, String> {
        let typed: crate::live_reliability::history::Document =
            serde_json::from_value(history.clone()).map_err(|error| error.to_string())?;
        let history_id = crate::live_reliability::checker::semantic_history_id(&typed)?;
        Ok(serde_json::json!({"schema_version":1,"history_id":history_id,
            "checker_id":"chaoscontrol-semantic-checker.v1","model":"register","profile_id":history["workload_profile"],
            "bounds":history["profile"]["bounds"],"completeness":history["completeness"],"verdict":"valid",
            "witness":[],"invalid":null,"unknown":null,"reference_status":"not_run"}))
    }
}

use crate::suite::support::*;

// `molten reliability campaign --dry-run` of a single-member disk loss: the selection is admitted,
// the in-memory guest cohort loses exactly one member's Raft namespace, and the restarted member
// reports its rebuild entered and finished. A malformed disk-loss selection is refused before any
// effect.

pub(super) fn campaign_ref(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

/// A three-guest `molten.live-cohort-campaign.v1` workload selection whose fault is `fault`.
pub(super) fn disk_loss_selection(fault: serde_json::Value) -> serde_json::Value {
    let guests = [
        ("172.16.0.10", "bd1", "192.168.1.252"),
        ("172.16.1.10", "a1-1", "192.168.1.239"),
        ("172.16.2.10", "a3-1", "192.168.1.132"),
    ];
    let endpoints: Vec<String> = guests.iter().map(|(address, ..)| format!("{address}:7500")).collect();
    let hosts: Vec<serde_json::Value> = guests
        .iter()
        .map(|(address, vm, host)| {
            serde_json::json!({"node":format!("node:molten-vm-{vm}"),"ssh":format!("root@{address}"),
                "peer_address":address,"endpoint":format!("{address}:7500"),"unit":"molten-coordination.service",
                "service_user":"molten","state_root":"/var/lib/molten",
                "authority_root":format!("/run/molten-controller/authority/molten-vm-{vm}"),
                "readiness_admission":"/run/molten-artifacts/authority/readiness-admission.json",
                "vm":{"host":vm,"ssh":format!("root@{host}"),"unit":format!("cloud-hypervisor-molten-vm-{vm}.service")}})
        })
        .collect();
    let profile = serde_json::json!({"schema":"molten.live-register-profile.v1","group":"group","service":"registry",
        "keys":["key"],"initial_value":null,"values":[1,2,3],"generator_ref":campaign_ref("generator"),
        "adapter_ref":campaign_ref("adapter"),"model_ref":campaign_ref("model"),"outcome_ref":campaign_ref("outcome"),
        "seed":11,"read_weight":1,"write_weight":1,"clients":["client-0"],"endpoints":endpoints,"concurrency":1,
        "operations":9,"control_operations":3,"consistency_model":"register",
        "recovery":{"timeout_ms":30_000,"stable_membership_observations":2,"require_all_endpoint_reads":true},
        "evidence":{"max_attempts_per_operation":1,"max_events":64,"max_uncertain":9,"max_bytes":1_048_576,
        "checker_states":100,"checker_branches":100,"checker_memo_bytes":4_096,"checker_reductions":10}});
    let identities: serde_json::Map<String, serde_json::Value> = [
        "molten-build",
        "deployment",
        "onixos-native-service",
        "service-profile",
        "artifact",
    ]
    .iter()
    .map(|key| ((*key).to_owned(), campaign_ref(key).into()))
    .collect();
    debug_assert_eq!(hosts.len(), guests.len());
    debug_assert_eq!(identities.len(), 5);
    serde_json::json!({"schema":"molten.live-cohort-campaign.v1","run_id":"cli-disk-loss",
        "environment":"onix-home-lan-3vm-v1","aspen_rev":"7d1cbbb9f0000000000000000000000000000000",
        "production_admission":"denied","cohort_run_id":"molten-raft-cohort-onix-home-lan-3vm-v1",
        "controller_address":"192.168.1.252","source_binding_ref":campaign_ref("source-binding"),
        "build_ref":"/nix/store/molten-startup-source-binding","product_executable":campaign_ref("molten executable"),
        "molten":"/run/current-system/sw/bin/molten","client_key":"/run/molten-controller/client.key",
        "peer_ports":[7400,7600],"profile":profile,"hosts":hosts,"checker_id":"chaoscontrol-native",
        "checker":{"executable":"/nix/store/semantic-history-contract/bin/semantic-history-contract",
            "executable_blake3":campaign_ref("checker image"),"checker_ref":campaign_ref("checker image"),
            "timeout_ms":20_000,"max_bytes":1_048_576},
        "identities":identities,"timing":{"request_deadline_ms":2_000,"probe_interval_ms":250,"reboot_return_ms":60_000},
        "scenario":{"kind":"workload","fault":{"fault":fault,"heal_deadline_ms":120_000,"recovery_deadline_ms":60_000,
            "stable_membership_ms":500,"final_read_deadline_ms":30_000}}})
}

/// Runs a dry-run campaign of `selection` into a fresh directory.
pub(super) fn dry_run_campaign(
    label: &str,
    selection: &serde_json::Value,
) -> CliResult<(crate::test_support::ProcessWorkspace, std::process::Output)> {
    let dir = temp_dir(label)?;
    let config = dir.join("selection.json");
    std::fs::write(&config, serde_json::to_vec(selection)?)?;
    let outcome = molten_cmd()
        .args(["reliability", "campaign", "--dry-run", "--config"])
        .arg(&config)
        .arg("--out")
        .arg(dir.join("out"))
        .output()?;
    Ok((dir, outcome))
}

// r[verify molten.testing.live_cohort_disk_loss]
#[test]
fn campaign_dry_run_of_a_disk_loss_wipes_one_namespace_and_observes_the_rebuild() -> CliResult<()> {
    let fault = serde_json::json!({"kind":"disk-loss","endpoint":"172.16.1.10:7500","down_ms":5_000});
    let (dir, outcome) = dry_run_campaign("campaign-disk-loss", &disk_loss_selection(fault))?;
    assert_success(&outcome, "disk-loss dry run");
    let out = dir.join("out");
    let summary: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("summary.json"))?)?;
    assert_eq!(summary["mode"], "dry-run", "{summary}");
    // The run retains its admitted selection, bound by digest in the summary.
    let selection = std::fs::read(out.join("selection.json"))?;
    assert_eq!(summary["selection_ref"], format!("blake3:{}", blake3::hash(&selection).to_hex()));
    let retained: serde_json::Value = serde_json::from_slice(&selection)?;
    assert_eq!((&retained["run_id"], &retained["scenario"]["kind"]), (&"cli-disk-loss".into(), &"workload".into()));
    let issues = summary["issues"].to_string();
    assert!(
        !issues.contains("fault-not-"),
        "the dry-run fault was applied, observed, healed and recovered: {issues}"
    );
    let effect: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("live-reliability/effects/disk-loss.json"))?)?;
    assert_eq!((&effect["class"], &effect["target_node"]), (&"disk_loss".into(), &"node:molten-vm-a1-1".into()));
    let namespace = [
        "/var/lib/molten/ledger/coordination/fabric-durability.redb",
        "/var/lib/molten/ledger/coordination/snapshots",
    ];
    let [node] = effect["nodes"].as_array().ok_or("nodes")?.as_slice() else {
        return Err(test_error(format!("one affected node: {effect}")));
    };
    assert_eq!(
        node["wipe"],
        serde_json::json!({"paths":namespace,"removed":namespace,"absent":true,"refusal":null})
    );
    assert_eq!(node["rebuild"], serde_json::json!({"entered":true,"finished":true}));
    let effects = std::fs::read_to_string(out.join("effects.jsonl"))?;
    let wiped = effects.lines().filter(|line| line.contains("rm -rf --")).collect::<Vec<_>>();
    assert_eq!(wiped.len(), 1, "one wipe, on the target only: {effects}");
    assert!(wiped[0].contains("\"target\":\"root@172.16.1.10\""), "{}", wiped[0]);
    assert!(wiped[0].contains(&format!("rm -rf -- {} {} &&", namespace[0], namespace[1])), "{}", wiped[0]);
    Ok(())
}

// r[verify molten.consensus.live_disk_loss_fault]
#[test]
fn campaign_refuses_a_malformed_disk_loss_selection_before_any_effect() -> CliResult<()> {
    for fault in [
        serde_json::json!({"kind":"disk-loss","endpoint":"172.16.9.10:7500","down_ms":5_000}),
        serde_json::json!({"kind":"disk-loss","endpoint":"172.16.1.10:7500","down_ms":120_001}),
        serde_json::json!({"kind":"disk-loss","endpoints":["172.16.0.10:7500","172.16.1.10:7500"],"down_ms":5_000}),
    ] {
        let (dir, outcome) = dry_run_campaign("campaign-disk-loss-refused", &disk_loss_selection(fault.clone()))?;
        assert_failure(&outcome, &format!("malformed disk-loss selection {fault}"));
        assert!(!dir.join("out/effects.jsonl").exists(), "no effect for {fault}");
    }
    Ok(())
}

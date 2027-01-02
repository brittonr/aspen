//! A complete synthetic campaign in the retained OnixOS shapes (`0a1f01c7` rail plus runner).
//! Tests mutate a scenario and rebuild, so every digest stays consistent unless a test breaks it.

#![cfg(test)]

pub(crate) const NODES: [(&str, &str); 3] = [
    ("node-a", "192.168.1.1"),
    ("node-b", "192.168.1.2"),
    ("node-c", "192.168.1.3"),
];

pub(crate) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) fn endpoint(address: &str) -> String {
    format!("{address}:7500")
}

/// Member `node`'s readiness probe key: one key per member, as a deployed cohort holds them.
pub(crate) fn probe_key(node: &str) -> iroh::SecretKey {
    let index = NODES.iter().position(|(name, _)| *name == node).expect("fixture node");
    iroh::SecretKey::from_bytes(&[101 + u8::try_from(index).expect("node index"); 32])
}

/// Mutable campaign inputs; [`Scenario::campaign`] renders the retained bytes.
pub(crate) struct Scenario {
    pub rail: serde_json::Value,
    /// The retained effect record; `null` retains no `effects/` file at all.
    pub effect: serde_json::Value,
    pub events: Vec<serde_json::Value>,
    pub readiness: std::collections::BTreeMap<String, serde_json::Value>,
    pub teardown: serde_json::Value,
    pub rail_receipt: serde_json::Value,
    pub operator: super::Operator,
    register: crate::live_reliability::profile::Register,
    fault_id: String,
    /// The rail's `run_scope_id`, which the source artifact, effect record and receipt repeat.
    run_id: String,
}

impl Scenario {
    /// `node-c | node-a node-b` for 500 ms, as the OnixOS self-test partitions `c|ab`.
    pub(crate) fn partition() -> Self {
        let rule = |node: &str, drops: &[&str]| {
            serde_json::json!({"node":node,"table":"onixos_live_partition_c",
            "drop_addresses":drops,"ruleset":"table inet onixos_live_partition_c {}\n"})
        };
        let node = |name: &str, address: &str, drops: &[&str], dropped: u64| {
            serde_json::json!({"node":name,
            "peer_address":address,"rule":rule(name, drops),"dropped_packets":dropped,"dropped_bytes":dropped * 60,
            "control_probe_ok":true,"residual_removed":true})
        };
        let nodes = vec![
            node("node-c", "192.168.1.3", &["192.168.1.1", "192.168.1.2"], 8),
            node("node-a", "192.168.1.1", &["192.168.1.3"], 0),
            node("node-b", "192.168.1.2", &["192.168.1.3"], 0),
        ];
        let sides = serde_json::json!({"left":["node-c"],"right":["node-a","node-b"]});
        let fault = serde_json::json!({"capability":"ssh_network","class":"network_partition","fault_id":"partition-c",
            "hold_ms":500,"partition":sides,"target_node":"node-c"});
        let mechanism = crate::live_reliability::fault::Mechanism::TemporaryPartition {
            left: vec![endpoint("192.168.1.3")],
            right: vec![endpoint("192.168.1.1"), endpoint("192.168.1.2")],
            duration_ms: 500,
        };
        debug_assert_eq!(nodes.len(), NODES.len());
        debug_assert_eq!(fault["class"], "network_partition");
        Self::new(fault, (mechanism, "temporary-partition", nodes))
    }

    /// The leader on `node-a` killed and restarted under a new PID.
    pub(crate) fn restart() -> Self {
        let nodes = vec![
            serde_json::json!({"node":"node-a","peer_address":"192.168.1.1","dropped_packets":0,
            "dropped_bytes":0,"control_probe_ok":true,"before_pid":923,"process_vanished":true,
            "restarted_pid":1017,"residual_removed":true}),
        ];
        let fault = serde_json::json!({"capability":"ssh_process","class":"process_restart","fault_id":"restart-leader",
            "hold_ms":500,"target_node":"node-a"});
        let mechanism = crate::live_reliability::fault::Mechanism::ProcessRestart {
            endpoint: endpoint("192.168.1.1"),
            down_ms: 500,
            snapshot_catch_up: false,
        };
        Self::new(fault, (mechanism, "process-restart", nodes))
    }

    /// No fault: the rail selects none, retains no effect, and records no fault stage, heal or
    /// recovery.
    pub(crate) fn no_fault() -> Self {
        let mut scenario = Self::restart();
        scenario.rail["faults"] = serde_json::json!([]);
        scenario.effect = serde_json::Value::Null;
        scenario.events = super::fixturehistory::events(&scenario.register, "", super::fixturehistory::Wave::NoFault);
        scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::NoFault;
        scenario
    }

    pub(super) fn new(
        fault: serde_json::Value,
        (mechanism, label, nodes): (crate::live_reliability::fault::Mechanism, &str, Vec<serde_json::Value>),
    ) -> Self {
        let fault_id = fault["fault_id"].as_str().expect("fault id").to_owned();
        let wave = match label {
            "temporary-partition" => super::fixturehistory::Wave::Partition,
            "majority-stop" => super::fixturehistory::Wave::QuorumLoss,
            _ => super::fixturehistory::Wave::ProcessLoss,
        };
        let mut effect = serde_json::json!({"schema":"onixos.live-fault-effect.v1","run_id":"molten-live-run",
            "fault_id":fault_id,"class":fault["class"],"mechanism":label,"target_node":fault["target_node"],
            "hold_ms":fault["hold_ms"],"nodes":nodes,"applied":true,"observed":true,"healed":true});
        if let Some(sides) = fault.get("partition") {
            effect["sides"] = sides.clone();
        }
        let register = register();
        let readiness = readiness(&crate::live_reliability::evidenceproof::tests::source_binding());
        debug_assert!(!fault_id.is_empty());
        debug_assert_eq!(readiness.len(), NODES.len());
        Self {
            rail: rail_profile(fault),
            effect,
            events: super::fixturehistory::events(&register, &fault_id, wave),
            readiness,
            teardown: serde_json::json!({"complete":true,"plan":"destroy-vm","vms":{"controller":{"terminated":true,
                "seconds":1.0,"within_bound":true}}}),
            rail_receipt: serde_json::json!({"schema":"onixos.live-reliability-receipt.v2","run_id":"molten-live-run",
                "facts":{"teardown_complete":true,"recovery_ready":true,"protocol_violations":[],"history_issues":[]}}),
            operator: operator(crate::live_reliability::fault::Profile {
                fault: mechanism,
                heal_deadline_ms: 2_000,
                recovery_deadline_ms: 2_000,
                stable_membership_ms: 100,
                final_read_deadline_ms: 1_000,
            }),
            register,
            fault_id,
            run_id: "molten-live-run".into(),
        }
    }

    /// The same campaign as the cohort driver retains run `target.run_id` in `target.environment`,
    /// its members signing readiness on `target.source_binding_ref`.
    pub(crate) fn retained_as(mut self, target: RetainedTarget<'_>) -> Self {
        self.rail["authority"]["run_scope_id"] = target.run_id.into();
        self.rail["authority"]["environment"] = target.environment.into();
        self.rail_receipt["run_id"] = target.run_id.into();
        if !self.effect.is_null() {
            self.effect["run_id"] = target.run_id.into();
        }
        self.readiness = readiness(target.source_binding_ref);
        self.run_id = target.run_id.into();
        self
    }

    /// Renders retained bytes; invocations bind the source digest, effect stages the record digest.
    pub(crate) fn campaign(&self) -> super::Campaign {
        let bytes = |value: &serde_json::Value| serde_json::to_vec_pretty(value).expect("fixture json");
        let profile = bytes(&self.rail);
        let product_profile = serde_json::to_vec(&self.register).expect("register");
        let admitted = crate::live_reliability::profile::admit(&self.register).expect("admitted register");
        let plan = serde_json::to_vec(&crate::live_reliability::generator::generate(&admitted).expect("plan"))
            .expect("plan json");
        let source_artifact =
            bytes(&serde_json::json!({"schema":"onixos.live-source-artifact.v1","run_id":self.run_id,
            "build_ref":"/nix/store/molten-startup-source-binding","inventory_ref":"nixos-test-driver:molten",
            "profile":super::digest(&profile),"product_profile":super::digest(&product_profile),
            "product_executable":reference("molten executable"),"plan":super::digest(&plan),
            "checkers":[reference("checker image")]}));
        let effect = bytes(&self.effect);
        let source_digest = super::digest(&source_artifact);
        let effect_digest = super::digest(&effect);
        let history = super::fixturehistory::history(&admitted, &self.events, super::fixturehistory::RunDigests {
            source: &source_digest,
            effect_ref: &effect_digest,
        });
        let history_id = crate::live_reliability::checker::semantic_history_id(
            &serde_json::from_value(history.clone()).expect("typed history"),
        )
        .expect("history id");
        let report = serde_json::json!({"schema_version":1,"history_id":history_id,
            "checker_id":"chaoscontrol-semantic-checker.v1","model":"register","profile_id":admitted.profile_ref(),
            "bounds":history["profile"]["bounds"],"completeness":history["completeness"],"verdict":"valid",
            "witness":[],"invalid":null,"unknown":null,"reference_status":"not_run"});
        debug_assert!(!source_digest.is_empty());
        debug_assert!(!effect_digest.is_empty());
        super::Campaign {
            profile,
            targets: bytes(&targets()),
            product_profile,
            plan,
            source_artifact,
            history: bytes(&history),
            rail_receipt: bytes(&self.rail_receipt),
            teardown: bytes(&self.teardown),
            reports: [("chaoscontrol-native".to_owned(), bytes(&report))].into(),
            effects: if self.effect.is_null() {
                std::collections::BTreeMap::new()
            } else {
                [(self.fault_id.clone(), effect)].into()
            },
            readiness: self.readiness.iter().map(|(node, document)| (node.clone(), bytes(document))).collect(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RetainedTarget<'a> {
    pub(crate) run_id: &'a str,
    pub(crate) environment: &'a str,
    pub(crate) source_binding_ref: &'a str,
}

/// Every node's retained readiness observation, signed by its own probe key on
/// `source_binding_ref`, its node id its member name.
fn readiness(source_binding_ref: &str) -> std::collections::BTreeMap<String, serde_json::Value> {
    NODES
        .iter()
        .map(|(node, address)| {
            let key = probe_key(node);
            let target_endpoint = endpoint(address);
            let (expected, verified) = crate::live_reliability::evidenceproof::tests::fixture_signed_by(
                crate::live_reliability::evidenceproof::tests::ProbeBinding {
                    node_id: node,
                    key: &key,
                    endpoint: &target_endpoint,
                    source_binding_ref,
                },
            );
            let admission = serde_json::json!({"probe_public_key":expected.probe_public_key,"state":expected.state});
            let document = serde_json::json!({"schema":"molten.live-readiness-observation.v2","node":node,
                "node_id":expected.challenge.node_id,"endpoint":endpoint(address),"setup_admission":admission,
                "admission":admission,"challenge":expected.challenge,"verified":verified});
            ((*node).to_owned(), document)
        })
        .collect()
}

/// The cohort's signed workload every fixture campaign runs.
pub(crate) fn register() -> crate::live_reliability::profile::Register {
    serde_json::from_value(
        serde_json::json!({"schema":"molten.live-register-profile.v1","group":"group","service":"registry",
        "keys":["key"],"initial_value":null,"values":[1,2,3],"generator_ref":reference("generator"),
        "adapter_ref":reference("adapter"),"model_ref":reference("model"),"outcome_ref":reference("outcome"),
        "seed":11,"read_weight":1,"write_weight":1,"clients":["client-0"],
        "endpoints":NODES.map(|(_, address)| endpoint(address)),"concurrency":1,"operations":9,
        "control_operations":3,"consistency_model":"register","recovery":{"timeout_ms":5_000,
        "stable_membership_observations":2,"require_all_endpoint_reads":true},"evidence":{
        "max_attempts_per_operation":1,"max_events":64,"max_uncertain":1,"max_bytes":1_048_576,
        "checker_states":100,"checker_branches":100,"checker_memo_bytes":4_096,"checker_reductions":10}}),
    )
    .expect("register profile")
}

fn rail_profile(fault: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"schema":"onixos.live-reliability-profile.v2","profile_id":"molten-live",
        "authority":{"grant_ref":"disposable:grant","run_scope_id":"molten-live-run","expires_tick":86_400_000},
        "checkers":[{"checker_id":"chaoscontrol-native","executable_blake3":reference("checker image"),
            "executable_ref":"/nix/store/semantic-history-contract/bin/semantic-history-contract",
            "lane":"chaos_control_native","model_ref":"register","outcome_semantics":"ok-fail-info-pending"}],
        "faults":[fault],"non_claims":super::PROVIDER_NON_CLAIMS})
}

fn targets() -> serde_json::Value {
    let targets: Vec<_> = NODES
        .iter()
        .map(|(node, address)| {
            serde_json::json!({"facts":{"node_id":node,"marker":"disposable_test",
            "capabilities":["ssh_process","ssh_network"]},"ssh_target":format!("root@{address}"),
            "service_unit":"molten-coordination.service","peer_address":address,"endpoints":[endpoint(address)],
            "state_root":"/var/lib/molten"})
        })
        .collect();
    serde_json::json!({"controller_address":"192.168.1.254","targets":targets})
}

fn operator(fault: crate::live_reliability::fault::Profile) -> super::Operator {
    let mut identities: std::collections::BTreeMap<String, String> =
        super::OPERATOR_IDENTITIES.iter().map(|key| ((*key).to_owned(), reference(key))).collect();
    identities.insert("artifact".into(), reference("molten executable"));
    super::Operator {
        fault,
        checker: crate::live_reliability::checker::Admitted {
            executable: "/nix/store/semantic-history-contract/bin/semantic-history-contract".into(),
            executable_blake3: reference("checker image"),
            checker_ref: reference("checker"),
            timeout_ms: 20_000,
            max_bytes: 1_048_576,
        },
        reference_checker: None,
        identities,
    }
}

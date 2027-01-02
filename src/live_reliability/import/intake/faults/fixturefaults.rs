//! Synthetic process-level campaigns beyond the original restart and partition: a stopped
//! majority, a guest VM reboot or power loss, and a single-member disk loss, in the effect shapes
//! the campaign driver retains.

impl super::super::fixture::Scenario {
    /// `node-a` and `node-b` stopped together for 500 ms and restarted under new PIDs.
    pub(crate) fn majority_stop() -> Self {
        let node = |name: &str, address: &str, (before_pid, restarted_pid): (u32, u32)| {
            serde_json::json!({"node":name,"peer_address":address,"rule":null,"dropped_packets":0,
            "dropped_bytes":0,"control_probe_ok":true,"before_pid":before_pid,"process_vanished":true,
            "restarted_pid":restarted_pid,"residual_removed":true})
        };
        let nodes = vec![
            node("node-a", "192.168.1.1", (923, 1017)),
            node("node-b", "192.168.1.2", (924, 1018)),
        ];
        let fault = serde_json::json!({"capability":"ssh_process","class":"majority_stop","fault_id":"stop-majority",
            "hold_ms":500,"target_node":"node-a"});
        let mechanism = crate::live_reliability::fault::Mechanism::MajorityStop {
            endpoints: vec![
                super::super::fixture::endpoint("192.168.1.1"),
                super::super::fixture::endpoint("192.168.1.2"),
            ],
            down_ms: 500,
        };
        debug_assert_eq!(nodes.len(), 2);
        debug_assert_eq!(fault["class"], "majority_stop");
        Self::new(fault, (mechanism, "majority-stop", nodes))
    }

    /// The guest VM serving `node-b` rebooted (`systemctl reboot`).
    pub(in super::super) fn vm_reboot() -> Self {
        let mechanism = crate::live_reliability::fault::Mechanism::VmReboot {
            endpoint: super::super::fixture::endpoint("192.168.1.2"),
            down_ms: 500,
        };
        Self::vm_outage(("vm_reboot", "vm-reboot", "reboot-b"), mechanism)
    }

    /// The guest VM serving `node-b` lost power (its `cloud-hypervisor-<vm>` unit killed and held
    /// stopped).
    pub(crate) fn vm_power_loss() -> Self {
        let mechanism = crate::live_reliability::fault::Mechanism::VmPowerLoss {
            endpoint: super::super::fixture::endpoint("192.168.1.2"),
            down_ms: 500,
        };
        Self::vm_outage(("vm_power_loss", "vm-power-loss", "power-loss-b"), mechanism)
    }

    /// `node-b` stopped, exactly its Raft namespace deleted, restarted under a new PID, and its
    /// rebuild reported entered and finished.
    pub(crate) fn disk_loss() -> Self {
        let namespace = crate::live_reliability::campaign::faults::raft_namespace("/var/lib/molten");
        let nodes = vec![
            serde_json::json!({"node":"node-b","peer_address":"192.168.1.2","rule":null,
            "dropped_packets":0,"dropped_bytes":0,"control_probe_ok":true,"before_pid":923,"process_vanished":true,
            "restarted_pid":1017,"residual_removed":true,"before_boot_id":null,"after_boot_id":null,
            "wipe":{"paths":namespace,"removed":namespace,"absent":true},
            "rebuild":{"entered":true,"finished":true}}),
        ];
        let fault = serde_json::json!({"capability":"ssh_guest","class":"disk_loss","fault_id":"disk-loss",
            "hold_ms":500,"target_node":"node-b"});
        let mechanism = crate::live_reliability::fault::Mechanism::DiskLoss {
            endpoint: super::super::fixture::endpoint("192.168.1.2"),
            down_ms: 500,
        };
        Self::new(fault, (mechanism, "disk-loss", nodes))
    }

    /// `node-b` back under a new boot id, with a restarted PID that may repeat.
    fn vm_outage(
        (class, label, fault_id): (&str, &str, &str),
        mechanism: crate::live_reliability::fault::Mechanism,
    ) -> Self {
        let nodes = vec![
            serde_json::json!({"node":"node-b","peer_address":"192.168.1.2","rule":null,"dropped_packets":0,
            "dropped_bytes":0,"control_probe_ok":true,"before_pid":923,"process_vanished":true,
            "restarted_pid":923,"residual_removed":true,"before_boot_id":"6f0c1d52-3b8e-4c55-9f0e-6a1c7a0b9e11",
            "after_boot_id":"a7d93f04-58c2-4e0b-8d6e-2f4b1c9e7a35"}),
        ];
        let fault = serde_json::json!({"capability":"ssh_host","class":class,"fault_id":fault_id,
            "hold_ms":500,"target_node":"node-b"});
        Self::new(fault, (mechanism, label, nodes))
    }
}

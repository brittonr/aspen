//! Typed views of the OnixOS rail files the intake reads. Provider documents the intake only
//! inspects stay open to new provider fields; records whose digest the history binds are closed.

/// The fields of `profile.json` (`onixos.live-reliability-profile.v2`) the intake binds.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Profile {
    pub schema: String,
    pub faults: Vec<Fault>,
    pub checkers: Vec<Checker>,
    pub non_claims: Vec<String>,
    pub authority: Authority,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Fault {
    pub fault_id: String,
    pub class: String,
    pub target_node: String,
    pub hold_ms: u64,
    pub partition: Option<Sides>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sides {
    pub left: Vec<String>,
    pub right: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Checker {
    pub checker_id: String,
    pub executable_blake3: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Authority {
    pub run_scope_id: String,
}

/// `targets.json`: the admitted nodes, their peer addresses and public endpoints.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Targets {
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Target {
    pub facts: Facts,
    pub peer_address: String,
    pub endpoints: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct Facts {
    pub node_id: String,
}

impl Targets {
    pub(super) fn node(&self, node: &str) -> Option<&Target> {
        self.targets.iter().find(|target| target.facts.node_id == node)
    }

    pub(super) fn serving(&self, endpoint: &str) -> Option<&Target> {
        self.targets.iter().find(|target| target.endpoints.iter().any(|served| served == endpoint))
    }
}

/// `source-artifact.json` (`onixos.live-source-artifact.v1`); its digest is every invocation's
/// `source_artifact`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceArtifact {
    pub schema: String,
    pub run_id: String,
    #[serde(rename = "build_ref")]
    pub _build_ref: String,
    #[serde(rename = "inventory_ref")]
    pub _inventory_ref: String,
    pub profile: String,
    pub product_profile: String,
    pub product_executable: String,
    pub plan: String,
    pub checkers: Vec<String>,
}

/// `effects/<fault_id>.json` (`onixos.live-fault-effect.v1`); its digest is the history's
/// `effect_record_ref`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Effect {
    pub schema: String,
    pub run_id: String,
    pub fault_id: String,
    pub class: String,
    pub mechanism: String,
    pub target_node: String,
    pub hold_ms: u64,
    pub sides: Option<Sides>,
    pub nodes: Vec<NodeEffect>,
    pub applied: bool,
    pub observed: bool,
    pub healed: bool,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NodeEffect {
    pub node: String,
    pub peer_address: String,
    pub rule: Option<Rule>,
    pub dropped_packets: u64,
    #[serde(rename = "dropped_bytes")]
    pub _dropped_bytes: u64,
    pub control_probe_ok: bool,
    pub before_pid: Option<u32>,
    pub process_vanished: Option<bool>,
    pub restarted_pid: Option<u32>,
    pub residual_removed: bool,
    /// Guest `/proc/sys/kernel/random/boot_id` before a VM reboot or power loss; absent from older
    /// records.
    #[serde(default = "absent_boot_id")]
    pub before_boot_id: Option<String>,
    /// Guest `/proc/sys/kernel/random/boot_id` after a VM reboot or power loss; absent from older
    /// records.
    #[serde(default = "absent_boot_id")]
    pub after_boot_id: Option<String>,
}

/// Records written before VM faults carry no boot id.
const fn absent_boot_id() -> Option<String> {
    None
}

impl NodeEffect {
    fn has_vanished(&self) -> bool {
        self.process_vanished == Some(true)
    }

    fn has_new_pid(&self) -> bool {
        self.restarted_pid.is_some() && self.restarted_pid != self.before_pid
    }

    /// A guest reboot or power loss resets pids, so only a changed boot id and some restarted pid
    /// prove it.
    fn has_rebooted(&self) -> bool {
        let has_boot_ids = self.before_boot_id.is_some() && self.after_boot_id.is_some();
        has_boot_ids && self.before_boot_id != self.after_boot_id && self.restarted_pid.is_some()
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    pub node: String,
    #[serde(rename = "table")]
    pub _table: String,
    pub drop_addresses: Vec<String>,
    #[serde(rename = "ruleset")]
    pub _ruleset: String,
}

impl Effect {
    /// Recomputes OnixOS `classify_effect` from the per-node evidence rather than trusting the
    /// record's own `observed`/`healed` flags.
    pub(super) fn is_observed_and_healed(&self) -> bool {
        let every =
            |predicate: &dyn Fn(&NodeEffect) -> bool| !self.nodes.is_empty() && self.nodes.iter().all(predicate);
        let is_observed = match self.class.as_str() {
            "network_partition" => {
                every(&|node| node.control_probe_ok && node.rule.is_some())
                    && self.nodes.iter().map(|node| node.dropped_packets).sum::<u64>() > 0
            }
            "process_restart" | "majority_stop" => every(&|node| node.has_vanished() && node.has_new_pid()),
            "vm_reboot" | "vm_power_loss" => every(&|node| node.has_vanished() && node.has_rebooted()),
            _ => false,
        };
        self.applied && self.observed && self.healed && is_observed && every(&|node| node.residual_removed)
    }
}

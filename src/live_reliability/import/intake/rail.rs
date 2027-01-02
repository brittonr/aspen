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
    /// The member's admitted state root, under which a disk loss deletes its Raft namespace;
    /// absent from older targets.
    #[serde(default = "absent_state_root")]
    pub state_root: Option<String>,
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
    /// What a disk loss deleted of the node's Raft namespace; absent from older records.
    #[serde(default = "absent_wipe")]
    pub wipe: Option<Wipe>,
    /// The rebuild the node reported after a disk loss; absent from older records.
    #[serde(default = "absent_rebuild")]
    pub rebuild: Option<Rebuild>,
}

/// A disk loss's deletion of one node's Raft namespace.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wipe {
    pub paths: Vec<String>,
    pub removed: Vec<String>,
    pub absent: bool,
    /// Why the driver stopped and deleted nothing; absent from older records.
    #[serde(default = "absent_refusal")]
    pub refusal: Option<String>,
}

/// What a node restarted after a disk loss reported of its rebuild.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rebuild {
    pub entered: bool,
    pub finished: bool,
}

impl Wipe {
    /// Exactly the Raft namespace under the member's admitted `state_root`, whose store existed
    /// and none of which remained, with nothing refused.
    // r[impl molten.testing.live_disk_loss_evidence]
    fn is_namespace_lost(&self, state_root: Option<&str>) -> bool {
        let namespace = state_root.map(crate::live_reliability::campaign::faults::raft_namespace);
        let is_namespace = namespace.is_some_and(|namespace| self.paths == namespace);
        let is_removed = self.paths.first().is_some_and(|store| self.removed.contains(store));
        let is_bounded = self.removed.iter().all(|path| self.paths.contains(path));
        is_namespace && is_removed && is_bounded && self.absent && self.refusal.is_none()
    }
}

/// Records written before VM faults carry no boot id.
const fn absent_boot_id() -> Option<String> {
    None
}

/// Records written before disk losses carry no wipe.
const fn absent_wipe() -> Option<Wipe> {
    None
}

/// Records written before disk losses carry no rebuild.
const fn absent_rebuild() -> Option<Rebuild> {
    None
}

/// Targets written before disk losses carry no state root.
const fn absent_state_root() -> Option<String> {
    None
}

/// Records written before target binding carry no refusal.
const fn absent_refusal() -> Option<String> {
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

    /// A disk loss deleted the node's Raft namespace under its admitted `state_root`, the node
    /// came back under a different nonzero PID than the nonzero one stopped, and it reported its
    /// rebuild entered and finished.
    // r[impl molten.testing.live_disk_loss_evidence]
    fn has_lost_state_and_rebuilt(&self, state_root: Option<&str>) -> bool {
        let has_rebuilt = self.rebuild.is_some_and(|rebuild| rebuild.entered && rebuild.finished);
        let pids = self.before_pid.zip(self.restarted_pid);
        let has_distinct_pids = pids.is_some_and(|(before, after)| before != 0 && after != 0 && before != after);
        let is_lost = self.wipe.as_ref().is_some_and(|wipe| wipe.is_namespace_lost(state_root));
        has_rebuilt && has_distinct_pids && is_lost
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
    pub(super) fn is_observed_and_healed(&self, targets: &Targets) -> bool {
        let state_root = |node: &str| targets.node(node).and_then(|target| target.state_root.as_deref());
        let every =
            |predicate: &dyn Fn(&NodeEffect) -> bool| !self.nodes.is_empty() && self.nodes.iter().all(predicate);
        let is_observed = match self.class.as_str() {
            "network_partition" => {
                every(&|node| node.control_probe_ok && node.rule.is_some())
                    && self.nodes.iter().map(|node| node.dropped_packets).sum::<u64>() > 0
            }
            "process_restart" | "majority_stop" => every(&|node| node.has_vanished() && node.has_new_pid()),
            "vm_reboot" | "vm_power_loss" => every(&|node| node.has_vanished() && node.has_rebooted()),
            "disk_loss" => {
                every(&|node| node.has_vanished() && node.has_lost_state_and_rebuilt(state_root(&node.node)))
            }
            _ => false,
        };
        // Only a disk loss deletes state; a wipe in any other record is not that fault's effect.
        let is_kind = self.class == "disk_loss" || self.nodes.iter().all(|node| node.wipe.is_none());
        let is_healed = self.applied && self.observed && self.healed && is_kind;
        let is_valid = is_healed && is_observed && every(&|node| node.residual_removed);
        debug_assert!(!is_valid || !self.nodes.is_empty());
        debug_assert!(!is_valid || (self.applied && self.observed && self.healed));
        is_valid
    }
}

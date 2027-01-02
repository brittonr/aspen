//! Fault mechanisms over root ssh against a cohort of Cloud Hypervisor guests (plan §2.6, adapted
//! to guest VMs). Nothing touches a physical host's own services:
//! - crash: in the guest, `systemctl kill -s SIGKILL` of the Molten unit, then `systemctl stop` for
//!   the hold; heal with `systemctl start`;
//! - majority stop: the same on a strict majority, so writes cannot commit until heal;
//! - partition: a dedicated `inet molten-fault` table inside each guest dropping member-to-member
//!   UDP; heal deletes it (the hosts' forwarding path between VM subnets is never changed, so the
//!   routed controller keeps reaching every public endpoint);
//! - VM reboot: `systemctl reboot` in the guest, observed when the guest stops answering, healed
//!   when it answers with a new boot id;
//! - VM power loss: on the physical host, `systemctl kill -s SIGKILL` of the guest's
//!   `cloud-hypervisor-<vm>` unit and a stop for the hold; healed by starting the unit and waiting
//!   for the guest's new boot;
//! - disk loss: the crash, then the deletion of exactly the member's Raft namespace (see
//!   [`diskloss`]); healed by a start, recovered once its probe reports its rebuild finished.
//!
//! The retained `onixos.live-fault-effect.v1` record states what each node showed.

#[derive(Debug, Clone)]
pub struct Selected {
    pub id: &'static str,
    pub class: &'static str,
    pub capability: &'static str,
    pub label: &'static str,
    pub hold_ms: u64,
    /// Affected members; for a partition, every member.
    pub targets: Vec<super::super::config::Host>,
    /// Partition sides as node ids.
    pub sides: Option<(Vec<String>, Vec<String>)>,
}

impl Selected {
    /// Kill-like faults are observed right after they are applied; a partition only after its
    /// counters show dropped traffic.
    pub fn is_observed_at_apply(&self) -> bool {
        self.sides.is_none()
    }

    /// VM reboot and VM power loss end in a new guest boot.
    pub fn is_boot_cycle(&self) -> bool {
        matches!(self.class, "vm_reboot" | "vm_power_loss")
    }

    pub fn rail_fault(&self) -> serde_json::Value {
        let mut fault = serde_json::json!({"capability":self.capability,"class":self.class,"fault_id":self.id,
            "hold_ms":self.hold_ms,"target_node":self.targets.first().map(|host| host.node.as_str())});
        if let Some(sides) = self.sides_json() {
            fault["partition"] = sides;
        }
        fault
    }

    fn sides_json(&self) -> Option<serde_json::Value> {
        self.sides.as_ref().map(|(left, right)| serde_json::json!({"left":left,"right":right}))
    }
}

/// What one node showed through the fault.
#[derive(Debug, Clone, Default)]
pub struct NodeState {
    pub before_pid: Option<u32>,
    pub process_vanished: Option<bool>,
    pub restarted_pid: Option<u32>,
    pub before_boot_id: Option<String>,
    pub after_boot_id: Option<String>,
    pub drop_addresses: Vec<String>,
    pub ruleset: Option<String>,
    pub dropped: (u64, u64),
    pub control_probe_ok: bool,
    pub residual_removed: bool,
    /// A disk loss's deletion of the member's Raft namespace.
    pub wipe: Option<diskloss::Wipe>,
    /// A disk loss's rebuild, as the restarted member reported it.
    pub rebuild: Option<diskloss::Rebuild>,
}

/// The selected fault, or `None` for a no-fault campaign.
pub fn select(
    admitted: &super::super::config::Admitted,
    mechanism: &crate::live_reliability::fault::Mechanism,
) -> Result<Option<Selected>, super::super::Denial> {
    let hosts = |endpoints: &[String]| -> Result<Vec<super::super::config::Host>, super::super::Denial> {
        endpoints
            .iter()
            .map(|endpoint| {
                admitted.serving(endpoint).cloned().ok_or_else(|| super::super::Denial::new("fault-endpoint"))
            })
            .collect()
    };
    let crash = |id, class, capability, label, hold_ms, targets| Selected {
        id,
        class,
        capability,
        label,
        hold_ms,
        targets,
        sides: None,
    };
    let selected = match mechanism {
        crate::live_reliability::fault::Mechanism::NoFault => return Ok(None),
        crate::live_reliability::fault::Mechanism::ProcessRestart { endpoint, down_ms, .. } => crash(
            "process-restart",
            "process_restart",
            "ssh_process",
            "process-restart",
            *down_ms,
            hosts(std::slice::from_ref(endpoint))?,
        ),
        crate::live_reliability::fault::Mechanism::MajorityStop { endpoints, down_ms } => {
            crash("majority-stop", "majority_stop", "ssh_process", "majority-stop", *down_ms, hosts(endpoints)?)
        }
        crate::live_reliability::fault::Mechanism::VmReboot { endpoint, down_ms } => {
            crash("vm-reboot", "vm_reboot", "ssh_guest", "vm-reboot", *down_ms, hosts(std::slice::from_ref(endpoint))?)
        }
        crate::live_reliability::fault::Mechanism::VmPowerLoss { endpoint, down_ms } => crash(
            "vm-power-loss",
            "vm_power_loss",
            "ssh_vm_host",
            "vm-power-loss",
            *down_ms,
            hosts(std::slice::from_ref(endpoint))?,
        ),
        crate::live_reliability::fault::Mechanism::DiskLoss { endpoint, down_ms } => {
            crash("disk-loss", "disk_loss", "ssh_guest", "disk-loss", *down_ms, hosts(std::slice::from_ref(endpoint))?)
        }
        crate::live_reliability::fault::Mechanism::TemporaryPartition {
            left,
            right,
            duration_ms,
        } => {
            let (left, right) = (hosts(left)?, hosts(right)?);
            let nodes =
                |side: &[super::super::config::Host]| side.iter().map(|host| host.node.clone()).collect::<Vec<_>>();
            Selected {
                id: "temporary-partition",
                class: "network_partition",
                capability: "ssh_network",
                label: "temporary-partition",
                hold_ms: *duration_ms,
                sides: Some((nodes(&left), nodes(&right))),
                targets: left.into_iter().chain(right).collect(),
            }
        }
    };
    debug_assert!(!selected.targets.is_empty());
    debug_assert!(!selected.id.is_empty());
    Ok(Some(selected))
}

/// Applies the fault to every target; returns their states and whether every action succeeded.
pub fn apply(session: &super::super::effects::Session<'_>, selected: &Selected) -> (Vec<NodeState>, bool) {
    let mut is_applied = true;
    let states = selected
        .targets
        .iter()
        .map(|host| {
            let mut state = NodeState::default();
            if selected.class == "network_partition" {
                state.drop_addresses = opposite(selected, host);
                let drops = state.drop_addresses.clone();
                is_applied &= session.run(host, &super::super::actions::Action::PartitionApply { drops }).is_success();
                return state;
            }
            state.before_pid = session.run(host, &super::super::actions::Action::MainPid).text().parse().ok();
            if selected.is_boot_cycle() {
                state.before_boot_id = boot_id(session, host);
            }
            is_applied &= match selected.class {
                "vm_reboot" => {
                    let reboot = session.run(host, &super::super::actions::Action::Reboot);
                    reboot.is_success() || reboot.exit == SSH_DISCONNECTED
                }
                "vm_power_loss" => session.run(host, &super::super::actions::Action::VmKill).is_success(),
                "disk_loss" => {
                    let wipe = diskloss::lose(session, host, state.before_pid);
                    let has_lost_state = wipe.has_lost_state();
                    state.wipe = Some(wipe);
                    has_lost_state
                }
                _ => session.run(host, &super::super::actions::Action::KillStop).is_success(),
            };
            state
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(states.len(), selected.targets.len());
    debug_assert!(!selected.class.is_empty());
    (states, is_applied)
}

/// A disk loss counts as applied only once its target reported a rebuild: a member that starts
/// as a voter did not lose its Raft state. Every other fault is unaffected.
// r[impl molten.testing.live_cohort_disk_loss]
pub fn has_entered_rebuild(selected: &Selected, states: &[NodeState]) -> bool {
    selected.class != "disk_loss" || states.iter().all(|state| state.rebuild.is_some_and(|rebuild| rebuild.entered))
}

/// Peer addresses on the other side of a partition from `host`.
fn opposite(selected: &Selected, host: &super::super::config::Host) -> Vec<String> {
    let Some((left, _)) = &selected.sides else {
        return Vec::new();
    };
    let is_left = |node: &str| left.iter().any(|member| member == node);
    selected
        .targets
        .iter()
        .filter(|peer| is_left(&peer.node) != is_left(&host.node))
        .map(|peer| peer.peer_address.clone())
        .collect()
}

/// `ssh` exits 255 when the connection drops, as it does under `systemctl reboot`.
pub const SSH_DISCONNECTED: i32 = 255;

pub fn boot_id(session: &super::super::effects::Session<'_>, host: &super::super::config::Host) -> Option<String> {
    let output = session.run(host, &super::super::actions::Action::BootId);
    let id = output.text();
    (output.is_success() && !id.is_empty()).then(|| id.to_owned())
}

pub mod diskloss;
mod phases;

mod facade {
    pub use super::diskloss::raft_namespace;
    pub use super::phases::effect_record;
    pub use super::phases::heal;
    pub use super::phases::observe;
    pub use super::phases::recover;
}

pub use self::facade::*;

//! Observe, heal and recover stages of a selected fault, and its retained effect record.

/// Whether every target shows the fault. Kill-like faults are checked right after apply, a disk
/// loss also by its namespace gone; a VM reboot is observed once the guest stops answering or
/// answers with a new boot id, and a VM power loss once the guest stops answering while its VM
/// unit is down; a partition once its counters dropped traffic while the controller still reached
/// every public endpoint.
pub fn observe(
    session: &super::super::super::effects::Session<'_>,
    selected: &super::Selected,
    states: &mut [super::NodeState],
    bound_ms: u64,
) -> bool {
    debug_assert_eq!(selected.targets.len(), states.len());
    debug_assert!(!selected.class.is_empty());
    for (host, state) in selected.targets.iter().zip(states.iter_mut()) {
        match selected.class {
            "network_partition" => observe_partition_target(session, host, state),
            "vm_reboot" | "vm_power_loss" => {
                let before = state.before_boot_id.clone();
                let is_down = session.wait_until(bound_ms, |session| {
                    let is_gone = super::boot_id(session, host).is_none_or(|id| Some(id) != before);
                    is_gone
                        && (selected.class == "vm_reboot"
                            || !session.run(host, &super::super::super::actions::Action::VmActive).is_success())
                });
                state.process_vanished = Some(before.is_some() && is_down);
            }
            _ => {
                let pid = state.before_pid.unwrap_or(0);
                let is_gone =
                    pid != 0 && session.run(host, &super::super::super::actions::Action::Vanished { pid }).is_success();
                state.process_vanished = Some(is_gone);
            }
        }
    }
    if selected.class == "network_partition" {
        let dropped: u64 = states.iter().map(|state| state.dropped.0).sum();
        return dropped > 0 && states.iter().all(|state| state.control_probe_ok && state.ruleset.is_some());
    }
    states.iter().all(|state| {
        state.process_vanished == Some(true) && state.wipe.as_ref().is_none_or(super::diskloss::Wipe::has_lost_state)
    })
}

/// Reverses the fault: start the stopped units, power the VM back on, wait for a guest's new boot,
/// or delete the partition table.
pub fn heal(
    session: &super::super::super::effects::Session<'_>,
    selected: &super::Selected,
    states: &mut [super::NodeState],
) -> bool {
    let bound_ms = session.config().timing.reboot_return_ms;
    debug_assert_eq!(selected.targets.len(), states.len());
    debug_assert!(bound_ms > 0);
    let mut is_healed = true;
    for (host, state) in selected.targets.iter().zip(states.iter_mut()) {
        is_healed &= match selected.class {
            "network_partition" => session.run(host, &super::super::super::actions::Action::PartitionHeal).is_success(),
            "vm_reboot" | "vm_power_loss" => {
                let is_started = selected.class == "vm_reboot"
                    || session.run(host, &super::super::super::actions::Action::VmStart).is_success();
                let before = state.before_boot_id.clone();
                is_started
                    && session.wait_until(bound_ms, |session| {
                        state.after_boot_id = super::boot_id(session, host);
                        state.after_boot_id.is_some() && state.after_boot_id != before
                    })
            }
            _ => session.run(host, &super::super::super::actions::Action::Start).is_success(),
        };
    }
    is_healed
}

/// Recovery evidence within `bound_ms`: no residual fault table, every affected unit active under
/// a fresh process that answers the controller's probe, and after a disk loss a rebuild that the
/// member reported finished.
pub fn recover(
    session: &super::super::super::effects::Session<'_>,
    selected: &super::Selected,
    states: &mut [super::NodeState],
    bound_ms: u64,
) -> bool {
    debug_assert_eq!(selected.targets.len(), states.len());
    debug_assert!(!selected.class.is_empty());
    for (host, state) in selected.targets.iter().zip(states.iter_mut()) {
        if selected.class == "network_partition" {
            state.residual_removed = session.run(host, &super::super::super::actions::Action::Residual).is_success();
            continue;
        }
        let is_active = session.wait_until(bound_ms, |session| {
            let output = session.run(host, &super::super::super::actions::Action::ActivePid);
            state.restarted_pid = output.text().parse().ok().filter(|pid| *pid != 0);
            output.is_success() && state.restarted_pid.is_some()
        });
        state.control_probe_ok = is_active
            && session.wait_until(bound_ms, |session| {
                super::super::super::workload::probe_view(session, &host.endpoint).is_some()
            });
        state.residual_removed = is_active;
        if selected.class == "disk_loss" {
            state.rebuild = Some(if state.control_probe_ok {
                super::diskloss::rebuild(session, host, bound_ms)
            } else {
                super::diskloss::Rebuild::default()
            });
        }
    }
    states
        .iter()
        .all(|state| state.residual_removed && state.rebuild.is_none_or(|rebuild| rebuild.finished))
}

/// `effects/<fault_id>.json` in the shape the intake binds.
pub fn effect_record(
    session: &super::super::super::effects::Session<'_>,
    selected: &super::Selected,
    states: &[super::NodeState],
    stages: [bool; 3],
) -> serde_json::Value {
    let [applied, observed, healed] = stages;
    let nodes: Vec<serde_json::Value> = selected
        .targets
        .iter()
        .zip(states)
        .map(|(host, state)| node_effect(selected, host, state))
        .collect();
    let mut record = serde_json::json!({"schema":"onixos.live-fault-effect.v1","run_id":session.config().run_id,
        "fault_id":selected.id,"class":selected.class,"mechanism":selected.label,
        "target_node":selected.targets.first().map(|host| host.node.as_str()),"hold_ms":selected.hold_ms,
        "nodes":nodes,"applied":applied,"observed":observed,"healed":healed});
    if let Some(sides) = selected.rail_fault().get("partition") {
        record["sides"] = sides.clone();
    }
    record
}

fn observe_partition_target(
    session: &super::super::super::effects::Session<'_>,
    host: &super::super::super::config::Host,
    state: &mut super::NodeState,
) {
    let listing = session.run(host, &super::super::super::actions::Action::PartitionCounters);
    state.dropped = super::super::super::actions::dropped(listing.text());
    state.ruleset = listing.is_success().then(|| listing.text().to_owned());
    state.control_probe_ok = super::super::super::workload::probe_view(session, &host.endpoint).is_some();
}

fn node_effect(
    selected: &super::Selected,
    host: &super::super::super::config::Host,
    state: &super::NodeState,
) -> serde_json::Value {
    let rule = state.ruleset.as_ref().map(|ruleset| {
        serde_json::json!({"node":host.node,"table":"molten-fault","drop_addresses":state.drop_addresses,
            "ruleset":ruleset})
    });
    let is_partition = selected.class == "network_partition";
    serde_json::json!({"node":host.node,"peer_address":host.peer_address,"rule":rule,
        "dropped_packets":state.dropped.0,"dropped_bytes":state.dropped.1,
        "control_probe_ok":state.control_probe_ok,
        "before_pid":if is_partition { None } else { state.before_pid },
        "process_vanished":state.process_vanished,"restarted_pid":state.restarted_pid,
        "before_boot_id":state.before_boot_id,"after_boot_id":state.after_boot_id,
        "residual_removed":state.residual_removed,"wipe":state.wipe,"rebuild":state.rebuild})
}

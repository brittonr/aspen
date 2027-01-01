//! The dry-run model of each root shell action, and of a member's Raft namespace: a process
//! started over a deleted namespace recreates it and rebuilds for one election before it votes.

/// Simulated packets each partition rule drops by observation time.
const DROPPED_PER_ADDRESS: u64 = 5;
/// Files under a state root that a disk loss keeps.
const KEPT: [&str; 3] = [
    "coordination-bootstrap.preserves",
    "startup-receipt.preserves",
    "health-receipt.preserves",
];

pub(super) fn act(
    state: &mut super::State,
    node: &str,
    action: &super::super::super::actions::Action,
    reboot_until: u64,
) -> super::super::super::ports::Output {
    let next_pid = state.next_pid;
    let rebuild_until = state.now_ns.saturating_add(super::ELECTION_MS * super::super::super::effects::NS_PER_MS);
    let Some(member) = state.members.get_mut(node) else {
        return super::output(255, "", "ssh: unknown host");
    };
    if let super::super::super::actions::Action::Start = action {
        if !member.running {
            (member.running, member.pid, member.observes) = (true, next_pid, false);
            member.rebuild_until = start_over_namespace(member, rebuild_until);
            state.next_pid = state.next_pid.saturating_add(1);
        }
        return super::output(0, "", "");
    }
    if let Some(result) = partition_action(member, action) {
        return result;
    }
    member_action(member, action, reboot_until)
}

fn partition_action(
    member: &mut super::Member,
    action: &super::super::super::actions::Action,
) -> Option<super::super::super::ports::Output> {
    let output = match action {
        super::super::super::actions::Action::PartitionApply { drops } if member.drops.is_none() => {
            member.drops = Some(drops.clone());
            super::output(0, "", "")
        }
        super::super::super::actions::Action::PartitionApply { .. } => {
            super::output(1, "", "Error: Could not process rule: File exists")
        }
        super::super::super::actions::Action::PartitionCounters => match &member.drops {
            Some(drops) => super::output(0, &listing(drops), ""),
            None => super::output(1, "", "Error: No such file or directory"),
        },
        super::super::super::actions::Action::PartitionHeal => match member.drops.take() {
            Some(_) => super::output(0, "", ""),
            None => super::output(1, "", "Error: No such file or directory"),
        },
        super::super::super::actions::Action::Residual => status(member.drops.is_none()),
        _ => return None,
    };
    Some(output)
}

fn member_action(
    member: &mut super::Member,
    action: &super::super::super::actions::Action,
    reboot_until: u64,
) -> super::super::super::ports::Output {
    match action {
        super::super::super::actions::Action::MainPid => super::output(0, &pid(member).to_string(), ""),
        super::super::super::actions::Action::KillStop | super::super::super::actions::Action::Stop => {
            member.running = false;
            super::output(0, "", "")
        }
        super::super::super::actions::Action::Vanished { pid: before } => status(!member.running && *before != 0),
        super::super::super::actions::Action::ActivePid if member.running => {
            super::output(0, &member.pid.to_string(), "")
        }
        super::super::super::actions::Action::ActivePid => super::output(3, "", "inactive"),
        super::super::super::actions::Action::BootId => {
            super::output(0, &format!("00000000-0000-4000-8000-{:012x}", member.boot), "")
        }
        super::super::super::actions::Action::Reboot => {
            (member.running, member.rebooting_until) = (false, Some(reboot_until));
            super::output(255, "", "Connection to host closed by remote host.")
        }
        super::super::super::actions::Action::ReadinessAdmission
        | super::super::super::actions::Action::VerifyReadiness { .. } => {
            super::output(1, "", "dry-run: no member readiness material")
        }
        super::super::super::actions::Action::Sample { .. } => super::output(0, &sample(member), ""),
        super::super::super::actions::Action::Script { .. } => {
            super::output(1, "", "dry-run: operator script not executed")
        }
        super::super::super::actions::Action::VmKill => {
            (member.powered, member.running, member.rebooting_until) = (false, false, None);
            super::output(0, "", "")
        }
        super::super::super::actions::Action::VmStart => {
            if !member.powered {
                (member.powered, member.rebooting_until) = (true, Some(reboot_until));
            }
            super::output(0, "", "")
        }
        super::super::super::actions::Action::VmActive => status(member.powered),
        super::super::super::actions::Action::Identify => identify(member),
        super::super::super::actions::Action::Wipe { pid, paths } => wipe(member, *pid, paths),
        super::super::super::actions::Action::Start
        | super::super::super::actions::Action::PartitionApply { .. }
        | super::super::super::actions::Action::PartitionCounters
        | super::super::super::actions::Action::PartitionHeal
        | super::super::super::actions::Action::Residual => super::output(1, "", "handled before member_action"),
    }
}

/// The guest's addresses and its unit's `ExecStart`, as the guest serving `member` reports them.
fn identify(member: &super::Member) -> super::super::super::ports::Output {
    let exec = format!(
        "argv[]=/run/current-system/sw/bin/molten reliability service serve --state-root {}",
        member.state_root
    );
    super::output(0, &format!("addresses=127.0.0.1,{}\nexec={{ {exec} ; }}\n", member.peer_address), "")
}

/// Deletes `paths` of a stopped member, printing those that existed.
fn wipe(member: &mut super::Member, pid: u32, paths: &[String]) -> super::super::super::ports::Output {
    if member.running || pid == 0 {
        return super::output(1, "", "the unit is still active");
    }
    let removed: Vec<&String> = paths.iter().filter(|path| member.files.remove(*path)).collect();
    super::output(0, &removed.iter().map(|path| format!("{path}\n")).collect::<String>(), "")
}

/// The Raft namespace and the kept files of a member whose state root is `state_root`.
pub(super) fn seeded(state_root: &str) -> std::collections::BTreeSet<String> {
    let kept = KEPT.iter().map(|name| format!("{}/{name}", state_root.trim_end_matches('/')));
    super::super::super::faults::raft_namespace(state_root).into_iter().chain(kept).collect()
}

/// A process started over a deleted Raft store recreates the namespace and rebuilds until
/// `rebuild_until`; one started over its store is a voter at once.
fn start_over_namespace(member: &mut super::Member, rebuild_until: u64) -> Option<u64> {
    let namespace = super::super::super::faults::raft_namespace(&member.state_root);
    let is_lost = namespace.first().is_some_and(|store| !member.files.contains(store));
    member.files.extend(namespace);
    is_lost.then_some(rebuild_until)
}

/// What `member`'s process reports of its rebuild at `now_ns`.
pub(super) fn rebuild_status(
    member: &super::Member,
    now_ns: u64,
) -> Option<crate::live_reliability::protocol::RebuildStatus> {
    member.rebuild_until.map(|until| {
        if until > now_ns {
            crate::live_reliability::protocol::RebuildStatus::Rebuilding
        } else {
            crate::live_reliability::protocol::RebuildStatus::Rebuilt
        }
    })
}

fn pid(member: &super::Member) -> u32 {
    if member.running { member.pid } else { 0 }
}

fn status(holds: bool) -> super::super::super::ports::Output {
    super::output(if holds { 0 } else { 1 }, "", "")
}

fn listing(drops: &[String]) -> String {
    let packets = u64::saturating_mul(DROPPED_PER_ADDRESS, drops.len() as u64);
    format!(
        "table inet molten-fault {{\n\tchain in {{\n\t\tip saddr {{ {} }} counter packets {packets} bytes {} \
         drop\n\t}}\n}}\n",
        drops.join(", "),
        packets.saturating_mul(60)
    )
}

fn sample(member: &super::Member) -> String {
    let state = if member.running { "active" } else { "inactive" };
    format!(
        "MainPID={}\nNRestarts=0\nActiveState={state}\nMemoryCurrent=67108864\nMemoryPeak=83886080\n\
         MemoryMax=1073741824\nTasksCurrent=24\nTasksMax=512\nCPUUsageNSec=1000000\nLimitNOFILE=4096\n\
         Fds=64\nRedbBytes=1048576\n",
        pid(member)
    )
}

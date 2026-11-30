//! The dry-run model of each root shell action.

/// Simulated packets each partition rule drops by observation time.
const DROPPED_PER_ADDRESS: u64 = 5;

pub(super) fn act(
    state: &mut super::State,
    node: &str,
    action: &super::super::actions::Action,
    reboot_until: u64,
) -> super::super::ports::Output {
    let next_pid = state.next_pid;
    let Some(member) = state.members.get_mut(node) else {
        return super::output(255, "", "ssh: unknown host");
    };
    match action {
        super::super::actions::Action::MainPid => super::output(0, &pid(member).to_string(), ""),
        super::super::actions::Action::KillStop | super::super::actions::Action::Stop => {
            member.running = false;
            super::output(0, "", "")
        }
        super::super::actions::Action::Vanished { pid: before } => status(!member.running && *before != 0),
        super::super::actions::Action::Start => {
            if !member.running {
                (member.running, member.pid, member.observes) = (true, next_pid, false);
                state.next_pid += 1;
            }
            super::output(0, "", "")
        }
        super::super::actions::Action::ActivePid if member.running => super::output(0, &member.pid.to_string(), ""),
        super::super::actions::Action::ActivePid => super::output(3, "", "inactive"),
        super::super::actions::Action::BootId => {
            super::output(0, &format!("00000000-0000-4000-8000-{:012x}", member.boot), "")
        }
        super::super::actions::Action::Reboot => {
            (member.running, member.rebooting_until) = (false, Some(reboot_until));
            super::output(255, "", "Connection to host closed by remote host.")
        }
        super::super::actions::Action::PartitionApply { drops } if member.drops.is_none() => {
            member.drops = Some(drops.clone());
            super::output(0, "", "")
        }
        super::super::actions::Action::PartitionApply { .. } => {
            super::output(1, "", "Error: Could not process rule: File exists")
        }
        super::super::actions::Action::PartitionCounters => match &member.drops {
            Some(drops) => super::output(0, &listing(drops), ""),
            None => super::output(1, "", "Error: No such file or directory"),
        },
        super::super::actions::Action::PartitionHeal => match member.drops.take() {
            Some(_) => super::output(0, "", ""),
            None => super::output(1, "", "Error: No such file or directory"),
        },
        super::super::actions::Action::Residual => status(member.drops.is_none()),
        super::super::actions::Action::ReadinessAdmission | super::super::actions::Action::VerifyReadiness { .. } => {
            super::output(1, "", "dry-run: no member readiness material")
        }
        super::super::actions::Action::Sample { .. } => super::output(0, &sample(member), ""),
        super::super::actions::Action::Script { .. } => super::output(1, "", "dry-run: operator script not executed"),
        super::super::actions::Action::VmKill => {
            (member.powered, member.running, member.rebooting_until) = (false, false, None);
            super::output(0, "", "")
        }
        super::super::actions::Action::VmStart => {
            if !member.powered {
                (member.powered, member.rebooting_until) = (true, Some(reboot_until));
            }
            super::output(0, "", "")
        }
        super::super::actions::Action::VmActive => status(member.powered),
    }
}

fn pid(member: &super::Member) -> u32 {
    if member.running { member.pid } else { 0 }
}

fn status(holds: bool) -> super::super::ports::Output {
    super::output(if holds { 0 } else { 1 }, "", "")
}

fn listing(drops: &[String]) -> String {
    let packets = DROPPED_PER_ADDRESS * drops.len() as u64;
    format!(
        "table inet molten-fault {{\n\tchain in {{\n\t\tip saddr {{ {} }} counter packets {packets} bytes {} \
         drop\n\t}}\n}}\n",
        drops.join(", "),
        packets * 60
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

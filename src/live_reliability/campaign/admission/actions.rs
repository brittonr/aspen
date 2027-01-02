//! The closed set of root shell actions the driver takes on a member, and their exact scripts.
//! Guest actions run in the member's Cloud Hypervisor guest; VM power actions run on the physical
//! host against the guest's `cloud-hypervisor-<vm>` unit. Every interpolated token was admitted by
//! [`super::config::admit`]; structured payloads travel base16-encoded (`basenc --base16 -d`), so
//! no rendered script can be extended by its inputs.

/// The dedicated partition table, created inside each guest (member-to-member UDP only, so the
/// controller's routed path to every public endpoint is untouched); the guests' own NixOS firewall
/// tables and the hosts' forwarding rules are never touched.
pub const FAULT_TABLE: &str = "inet molten-fault";

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Action {
    /// The unit's `MainPID` (0 when inactive).
    MainPid,
    /// `systemctl kill -s SIGKILL`, then `systemctl stop` so `Restart=` cannot revive it.
    KillStop,
    /// Exit 0 only when `pid` is gone and the unit is not active.
    Vanished {
        pid: u32,
    },
    Start,
    Stop,
    /// Exit 0 with the new `MainPID` only when the unit is active.
    ActivePid,
    BootId,
    Reboot,
    /// Create the fault table and drop member UDP from and to `drops` (exits non-zero if a residual
    /// table already exists).
    PartitionApply {
        drops: Vec<String>,
    },
    PartitionCounters,
    PartitionHeal,
    /// Exit 0 only when no fault table remains.
    Residual,
    ReadinessAdmission,
    /// `molten reliability verify-readiness` as the service user, for one endpoint descriptor.
    VerifyReadiness {
        descriptor: Vec<u8>,
    },
    /// One resource sample: `systemctl show` properties, open descriptors, Redb size.
    Sample {
        redb: String,
    },
    /// An operator-declared script from the campaign config (membership probes, runbook steps).
    Script {
        script: String,
    },
    /// Abrupt VM power loss on the physical host: SIGKILL the VM unit, then stop it so its
    /// `Restart=` cannot power the guest back on during the hold.
    VmKill,
    VmStart,
    /// Exit 0 only when the VM unit is active.
    VmActive,
    /// Deletes exactly `paths`, the member's Raft namespace, once `pid` is gone and the unit is not
    /// active; prints each path that existed, and exits 0 only when none of them remains.
    Wipe {
        pid: u32,
        paths: Vec<String>,
    },
    /// The guest's IPv4 addresses and the unit's `ExecStart`, which names its state root; read
    /// before a disk loss stops anything, to bind the ssh destination to the selected member.
    Identify,
}

impl Action {
    /// Whether the action runs on the guest's physical host rather than in the guest.
    pub fn is_on_vm_host(&self) -> bool {
        matches!(self, Self::VmKill | Self::VmStart | Self::VmActive)
    }

    pub fn script(&self, config: &super::super::config::Selection, host: &super::super::config::Host) -> String {
        let unit = &host.unit;
        debug_assert!(!unit.is_empty());
        let rendered = match self {
            Self::MainPid => format!("systemctl show -p MainPID --value {unit}"),
            Self::KillStop => format!("systemctl kill -s SIGKILL {unit} && systemctl stop {unit}"),
            Self::Vanished { pid } => {
                format!("! kill -0 {pid} 2>/dev/null && ! systemctl is-active --quiet {unit}")
            }
            Self::Start => format!("systemctl start {unit}"),
            Self::Stop => format!("systemctl stop {unit}"),
            Self::ActivePid => {
                format!("systemctl is-active --quiet {unit} && systemctl show -p MainPID --value {unit}")
            }
            Self::BootId => "cat /proc/sys/kernel/random/boot_id".into(),
            Self::Reboot => "systemctl reboot".into(),
            Self::PartitionApply { drops } => partition(&config.peer_ports, drops),
            Self::PartitionCounters => format!("nft list table {FAULT_TABLE}"),
            Self::PartitionHeal => format!("nft delete table {FAULT_TABLE}"),
            Self::Residual => format!("! nft list table {FAULT_TABLE} >/dev/null 2>&1"),
            Self::ReadinessAdmission => format!("cat {}", host.readiness_admission),
            Self::VerifyReadiness { descriptor } => verify_readiness(config, host, descriptor),
            Self::Sample { redb } => sample(host, redb),
            Self::Script { script } => script.clone(),
            Self::VmKill => format!("systemctl kill -s SIGKILL {vm} && systemctl stop {vm}", vm = host.vm.unit),
            Self::VmStart => format!("systemctl start {}", host.vm.unit),
            Self::VmActive => format!("systemctl is-active --quiet {}", host.vm.unit),
            Self::Wipe { pid, paths } => wipe(unit, *pid, paths),
            Self::Identify => format!(
                "echo \"addresses=$(ip -4 -o addr show | awk '{{print $4}}' | cut -d/ -f1 | paste -sd, -)\" \
                 && echo \"exec=$(systemctl show -p ExecStart --value {unit})\""
            ),
        };
        debug_assert!(!rendered.is_empty());
        rendered
    }
}

/// Refuses to touch a running member; removes nothing outside `paths`, which
/// [`super::faults::raft_namespace`] built from the admitted state root.
fn wipe(unit: &str, pid: u32, paths: &[String]) -> String {
    let paths = paths.join(" ");
    format!(
        "! kill -0 {pid} 2>/dev/null && ! systemctl is-active --quiet {unit} \
         && for p in {paths}; do if [ -e \"$p\" ]; then echo \"$p\"; fi; done \
         && rm -rf -- {paths} && for p in {paths}; do if [ -e \"$p\" ]; then exit 1; fi; done"
    )
}

fn partition(ports: &[u16], drops: &[String]) -> String {
    let ports = ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    let addresses = drops.join(", ");
    debug_assert!(!ports.is_empty());
    debug_assert!(!addresses.is_empty());
    let chain = |name: &str, hook: &str| {
        format!("nft add chain {FAULT_TABLE} {name} '{{ type filter hook {hook} priority -10; policy accept; }}'")
    };
    let rule = |name: &str, direction: &str| {
        format!(
            "nft add rule {FAULT_TABLE} {name} ip {direction} {{ {addresses} }} udp dport {{ {ports} }} counter drop"
        )
    };
    [
        format!("nft create table {FAULT_TABLE}"),
        chain("in", "input"),
        chain("out", "output"),
        rule("in", "saddr"),
        rule("out", "daddr"),
    ]
    .join(" && ")
}

fn verify_readiness(
    config: &super::super::config::Selection,
    host: &super::super::config::Host,
    descriptor: &[u8],
) -> String {
    let encoded: String = descriptor.iter().map(|byte| format!("{byte:02X}")).collect();
    let (root, user) = (&host.state_root, &host.service_user);
    format!(
        "d=$(mktemp -d /run/molten-campaign.XXXXXX) && printf '%s' {encoded} | basenc -d --base16 \
         > \"$d/endpoint.json\" \
         && chown -R {user} \"$d\" && runuser -u {user} -- {molten} reliability verify-readiness \
         --state-root {root} --node-id {node} --source-binding-ref {binding} \
         --startup-receipt {root}/startup-receipt.preserves --health-receipt {root}/health-receipt.preserves \
         --endpoint-proof \"$d/endpoint.json\"; s=$?; rm -rf \"$d\"; exit $s",
        molten = config.molten,
        node = host.node,
        binding = config.source_binding_ref,
    )
}

fn sample(host: &super::super::config::Host, redb: &str) -> String {
    let (unit, properties) = (&host.unit, super::super::soak::PROPERTIES);
    format!(
        "systemctl show -p {properties} {unit} && pid=$(systemctl show -p MainPID --value {unit}) \
         && echo \"Fds=$(ls /proc/$pid/fd | wc -l)\" && echo \"RedbBytes=$(stat -c %s {redb})\""
    )
}

/// Total dropped packets and bytes over every `counter packets N bytes M` in an `nft list` dump.
pub fn dropped(listing: &str) -> (u64, u64) {
    let words: Vec<&str> = listing.split_whitespace().collect();
    words
        .windows(5)
        .filter(|window| window[0] == "counter" && window[1] == "packets" && window[3] == "bytes")
        .fold((0, 0), |(packets, bytes), window| {
            let count = |word: &str| word.trim_end_matches(',').parse::<u64>().unwrap_or(0);
            (packets.saturating_add(count(window[2])), bytes.saturating_add(count(window[4])))
        })
}

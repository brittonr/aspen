//! `molten.live-cohort-campaign.v1`: one campaign selection over a cohort of Cloud Hypervisor guest
//! VMs, one or more per physical host, exported from `config/live-reliability/cohort-campaign.ncl`.
//! Addressing (guest subnets, routes, host addresses) is configuration only. Every token that
//! reaches a remote shell is admitted here as a closed character set, so the rendered root ssh
//! scripts cannot be extended.

pub const SCHEMA: &str = "molten.live-cohort-campaign.v1";
/// D2: the base live engine runs 3 or 5 static voters.
const VOTER_COUNTS: [usize; 2] = [3, 5];
const MAX_FAULT_DEADLINE_MS: u64 = 120_000;
const MAX_REBOOT_RETURN_MS: u64 = 600_000;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub schema: String,
    /// This campaign run; the rail's `run_scope_id`.
    pub run_id: String,
    pub environment: String,
    /// The exact deployed Aspen commit R.
    pub aspen_rev: String,
    /// Must be [`super::DENIAL_MODE`].
    pub production_admission: String,
    /// The protocol run id every member grant admits (`molten.live-cohort.v1` `run_id`).
    pub cohort_run_id: String,
    pub controller_address: String,
    pub source_binding_ref: String,
    /// Store path of the deployed `molten-startup-source-binding`.
    pub build_ref: String,
    /// BLAKE3 of the deployed `molten` executable; the operator's `artifact` identity.
    pub product_executable: String,
    /// The `molten` executable on every member.
    pub molten: String,
    /// Controller-side client key (JSON array of 32 secret bytes).
    pub client_key: String,
    /// Member-to-member UDP ports a partition cuts; the public TCP endpoint stays reachable.
    pub peer_ports: Vec<u16>,
    /// The cohort's signed workload; every node refuses another profile.
    pub profile: crate::live_reliability::profile::Register,
    pub hosts: Vec<Host>,
    pub checker_id: String,
    pub checker: crate::live_reliability::checker::Admitted,
    /// The operator's closed identity set (`intake::OPERATOR_IDENTITIES`).
    pub identities: std::collections::BTreeMap<String, String>,
    pub timing: Timing,
    pub scenario: Scenario,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub node: String,
    /// `root@<guest>`: in-guest fault mechanisms need root.
    pub ssh: String,
    pub peer_address: String,
    pub endpoint: String,
    pub unit: String,
    pub service_user: String,
    pub state_root: String,
    /// Controller-side client authority root for this member.
    pub authority_root: String,
    /// Member-side grant-derived readiness admission, recorded before any probe.
    pub readiness_admission: String,
    pub vm: Vm,
}

/// The guest's placement: the physical host whose `cloud-hypervisor-<vm>` unit runs it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vm {
    /// Physical host name, for records.
    pub host: String,
    /// `root@<physical host>`, for VM power actions only.
    pub ssh: String,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub request_deadline_ms: u64,
    pub probe_interval_ms: u64,
    pub reboot_return_ms: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum Scenario {
    /// One fault (or none) over the whole plan, then intake, check and import. A snapshot catch-up
    /// run selects the catch-up process restart (`snapshot_catch_up` on its mechanism).
    Workload {
        fault: crate::live_reliability::fault::Profile,
    },
    /// Replay a captured signed write after failover and restart of `member`.
    StaleEpochReplay {
        member: String,
    },
    MembershipProbes {
        probes: Vec<super::super::membership::Probe>,
    },
    ResourceSoak {
        declared: super::super::soak::Declared,
        /// The member's Redb file whose size is sampled.
        redb: String,
    },
    OperatorRecovery {
        steps: Vec<super::super::runbook::Step>,
    },
}

/// A config that passed [`admit`], with its admitted workload.
#[derive(Debug, Clone)]
pub struct Admitted {
    pub config: Selection,
    pub profile: crate::live_reliability::profile::Admitted,
}

impl Admitted {
    pub fn host(&self, node: &str) -> Option<&Host> {
        self.config.hosts.iter().find(|host| host.node == node)
    }

    pub fn serving(&self, endpoint: &str) -> Option<&Host> {
        self.config.hosts.iter().find(|host| host.endpoint == endpoint)
    }

    pub fn endpoints(&self) -> std::collections::BTreeSet<String> {
        self.config.hosts.iter().map(|host| host.endpoint.clone()).collect()
    }
}

// r[impl molten.testing.live_cohort_campaign]
pub fn admit(config: Selection) -> Result<Admitted, super::super::Denial> {
    admit_identity(&config)?;
    admit_hosts(&config)?;
    let profile = crate::live_reliability::profile::admit(&config.profile)
        .map_err(|issue| super::super::Denial::new(format!("profile:{}", issue.as_str())))?;
    let profile_endpoints: std::collections::BTreeSet<&str> =
        config.profile.endpoints.iter().map(String::as_str).collect();
    let served: std::collections::BTreeSet<&str> = config.hosts.iter().map(|host| host.endpoint.as_str()).collect();
    if profile_endpoints != served || config.profile.endpoints.len() != config.hosts.len() {
        return Err(super::super::Denial::new("profile-endpoints-differ-from-hosts"));
    }
    admit_timing(&config.timing)?;
    let admitted = Admitted { config, profile };
    admit_scenario(&admitted)?;
    Ok(admitted)
}

fn admit_identity(config: &Selection) -> Result<(), super::super::Denial> {
    let checks = [
        (config.schema == SCHEMA, "schema"),
        (config.production_admission == super::super::DENIAL_MODE, "denial-mode-required"),
        (super::super::tokens::is_name(&config.run_id), "run-id"),
        (super::super::tokens::is_name(&config.cohort_run_id), "cohort-run-id"),
        (super::super::tokens::is_environment(&config.environment), "environment"),
        (super::super::tokens::is_revision(&config.aspen_rev), "aspen-rev"),
        (crate::live_reliability::profile::is_ref(&config.source_binding_ref), "source-binding-ref"),
        (crate::live_reliability::profile::is_ref(&config.product_executable), "product-executable"),
        (super::super::tokens::is_path(&config.build_ref), "build-ref"),
        (super::super::tokens::is_path(&config.molten), "molten-path"),
        (super::super::tokens::is_path(&config.client_key), "client-key"),
        (super::super::tokens::is_name(&config.checker_id), "checker-id"),
        (config.checker.executable_blake3 == config.checker.checker_ref, "checker-ref"),
        (crate::live_reliability::profile::is_ref(&config.checker.executable_blake3), "checker-digest"),
    ];
    first_failure(&checks)
}

fn admit_hosts(config: &Selection) -> Result<(), super::super::Denial> {
    if !VOTER_COUNTS.contains(&config.hosts.len()) {
        return Err(super::super::Denial::new("voter-count"));
    }
    let controller = super::super::tokens::ipv4(&config.controller_address)
        .ok_or_else(|| super::super::Denial::new("controller-address"))?;
    let ports: std::collections::BTreeSet<u16> = config.peer_ports.iter().copied().collect();
    let is_bad_port_count = ports.is_empty() || ports.len() != config.peer_ports.len();
    let is_bad_port_values = ports.len() > 8 || ports.contains(&0);
    if is_bad_port_count || is_bad_port_values {
        return Err(super::super::Denial::new("peer-ports"));
    }
    for host in &config.hosts {
        admit_host(host, controller, &ports)?;
    }
    let distinct = |field: fn(&Host) -> &str| {
        config.hosts.iter().map(field).collect::<std::collections::BTreeSet<_>>().len() == config.hosts.len()
    };
    let is_distinct = distinct(|h| &h.node) && distinct(|h| &h.ssh) && distinct(|h| &h.peer_address);
    if !is_distinct || !distinct(|h| &h.endpoint) || !distinct(|h| &h.authority_root) {
        return Err(super::super::Denial::new("duplicate-host"));
    }
    let vms: std::collections::BTreeSet<(&str, &str)> =
        config.hosts.iter().map(|host| (host.vm.ssh.as_str(), host.vm.unit.as_str())).collect();
    if vms.len() != config.hosts.len() {
        return Err(super::super::Denial::new("duplicate-vm"));
    }
    debug_assert!(VOTER_COUNTS.contains(&config.hosts.len()));
    debug_assert_eq!(vms.len(), config.hosts.len());
    Ok(())
}

fn admit_host(
    host: &Host,
    controller: std::net::Ipv4Addr,
    peer_ports: &std::collections::BTreeSet<u16>,
) -> Result<(), super::super::Denial> {
    let address =
        super::super::tokens::ipv4(&host.peer_address).ok_or_else(|| super::super::Denial::new("peer-address"))?;
    let endpoint: Option<std::net::SocketAddr> = host.endpoint.parse().ok();
    let is_bound = endpoint.is_some_and(|endpoint| {
        endpoint.ip() == std::net::IpAddr::V4(address) && endpoint.port() != 0 && !peer_ports.contains(&endpoint.port())
    });
    let checks = [
        (super::super::tokens::is_name(&host.node) && !host.node.contains('/'), "node"),
        (super::super::tokens::is_ssh_target(&host.ssh), "ssh-target"),
        (address != controller, "controller-is-member"),
        (is_bound, "endpoint-not-bound-to-peer-address"),
        (super::super::tokens::is_unit(&host.unit), "unit"),
        (super::super::tokens::is_user(&host.service_user), "service-user"),
        (super::super::tokens::is_path(&host.state_root), "state-root"),
        (super::super::tokens::is_path(&host.authority_root), "authority-root"),
        (super::super::tokens::is_path(&host.readiness_admission), "readiness-admission"),
        (super::super::tokens::is_name(&host.vm.host), "vm-host"),
        (super::super::tokens::is_ssh_target(&host.vm.ssh) && host.vm.ssh != host.ssh, "vm-host-ssh-target"),
        (super::super::tokens::is_unit(&host.vm.unit), "vm-unit"),
    ];
    first_failure(&checks)?;
    debug_assert!(is_bound);
    debug_assert_ne!(address, controller);
    Ok(())
}

fn admit_timing(timing: &Timing) -> Result<(), super::super::Denial> {
    let checks = [
        ((1..=MAX_FAULT_DEADLINE_MS).contains(&timing.request_deadline_ms), "request-deadline"),
        ((1..=60_000).contains(&timing.probe_interval_ms), "probe-interval"),
        ((1..=MAX_REBOOT_RETURN_MS).contains(&timing.reboot_return_ms), "reboot-return"),
    ];
    first_failure(&checks)
}

fn admit_scenario(admitted: &Admitted) -> Result<(), super::super::Denial> {
    match &admitted.config.scenario {
        Scenario::Workload { fault } => admit_workload_fault(admitted, fault),
        Scenario::StaleEpochReplay { member } => match admitted.host(member) {
            Some(_) => Ok(()),
            None => Err(super::super::Denial::new("replay-member")),
        },
        Scenario::MembershipProbes { probes } => super::super::membership::admit(admitted, probes),
        Scenario::ResourceSoak { declared, redb } => admit_soak(admitted, declared, redb),
        Scenario::OperatorRecovery { steps } => super::super::runbook::admit(admitted, steps),
    }
}

/// The fault profile against the cohort, and a catch-up restart against the workload's plan.
fn admit_workload_fault(
    admitted: &Admitted,
    fault: &crate::live_reliability::fault::Profile,
) -> Result<(), super::super::Denial> {
    let denial =
        |issue: crate::live_reliability::fault::Issue| super::super::Denial::new(format!("fault:{}", issue.as_str()));
    crate::live_reliability::fault::admit(fault, &admitted.endpoints()).map_err(denial)?;
    if !fault.fault.is_snapshot_catch_up() {
        return Ok(());
    }
    let plan = crate::live_reliability::generator::generate(&admitted.profile)
        .map_err(|issue| super::super::Denial::new(format!("plan:{}", issue.as_str())))?;
    crate::live_reliability::fault::admit_plan(&fault.fault, &plan).map_err(denial)
}

fn admit_soak(
    admitted: &Admitted,
    declared: &super::super::soak::Declared,
    redb: &str,
) -> Result<(), super::super::Denial> {
    let nodes: std::collections::BTreeSet<String> = admitted.config.hosts.iter().map(|h| h.node.clone()).collect();
    let checks = [
        (declared.hosts == nodes, "soak-hosts"),
        (super::super::tokens::is_path(redb), "soak-redb-path"),
        ((1..=declared.max_gap_ms).contains(&declared.interval_ms), "soak-interval"),
    ];
    first_failure(&checks)
}

fn first_failure(checks: &[(bool, &str)]) -> Result<(), super::super::Denial> {
    match checks.iter().find(|(holds, _)| !holds) {
        Some((_, reason)) => Err(super::super::Denial::new(*reason)),
        None => Ok(()),
    }
}

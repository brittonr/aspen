# Multi-host dynamic Raft and cross-host qualification environment declaration for
# `live-raft-dynamic-v1` (`dynamic-environment-declaration.v1`).
#
# Four isolated Cloud Hypervisor guests across four distinct physical hosts and four distinct fault
# domains (`britton-desktop`, `aspen1`, `aspen3`, `aspen2`), each on its own routed `/24` VM subnet
# over the `192.168.1.0/24` L2 LAN without NAT. Dynamic single-server membership reconfiguration
# starts with three voters (`molten-vm-bd1`, `molten-vm-a1-1`, `molten-vm-a3-1`), adds the fourth
# voter (`molten-vm-a2-1`) under active writes and faults (partition, `SIGKILL`, VM reboot, and
# mandatory `single-member-disk-loss`), and shrinks back to three voters (`3 -> 4 -> 3`).
#
# Independent physical placement readback is mandatory before populating any `*-cross-host`
# capability family: a guest-signed `EndpointId` alone proves guest identity, not physical host
# placement. This declaration never populates `*-nixos-vm` rows and never modifies static H1
# (`onix-home-lan-3vm-v1.ncl` / `live-raft-static-v1`).
#
# Key provenance:
# - `molten-vm-bd1`, `molten-vm-a1-1`, `molten-vm-a3-1`, and `controller_client_public_key` carry
#   the deployed cohort Ed25519 keys recorded in `onix-home-lan-3vm-v1.ncl`.
# - `molten-vm-a2-1` carries a deterministic RFC 8032 Ed25519 key placeholder (`aspen2` joining
#   voter); amend with deployed `vars/per-machine/molten-vm-a2-1/molten-cohort-node/probe.entry.json`
#   before any real production policy admission.
let DynamicDeclaration = import "../dynamic-declaration.ncl" in
let Guest = {
  hypervisor = "cloud-hypervisor",
  peer_port = 7400,
  client_port = 7600,
  public_port = 7500,
}
in
{
  schema = DynamicDeclaration.schema,
  environment = "onix-home-lan-4vm-dynamic-v1",
  algorithm_profile = DynamicDeclaration.engine.algorithm_profile,
  profile_version = DynamicDeclaration.engine.profile_version,
  implementation_id = DynamicDeclaration.engine.implementation_id,
  execution_rail = "multi-host-lan",
  membership = {
    mode = "dynamic-single-server-v1",
    initial_voters = 3,
    min_voters = 3,
    max_voters = 4,
    reconfiguration_sequence = [3, 4, 3],
  },
  hosts = [
    {
      member = "molten-vm-bd1",
      node_id = "node:molten-vm-bd1",
      initial_role = "voter",
      fault_domain = "rack-lan-bd",
      address = "172.16.0.21",
      vm_subnet = "172.16.0.0/24",
      physical_host = "britton-desktop",
      physical_address = "192.168.1.252",
      physical_interface = "enp13s0",
      hardware = "guest on Ryzen 9 9950X3D workstation; virtio-blk image on ext4 NVMe; VM unit MemorySwapMax=0, MemoryMin=infinity, CPUWeight=10000, so the guest never swaps",
      co_tenancy = ["operator-workstation", "underclass-gateway", "campaign-controller", "agent-swarm"],
      probe_public_key = "70826b97c6458d92f81b99128ff7f2415b1368f12903843df25c65bd9ee1b510",
    }
    & Guest,
    {
      member = "molten-vm-a1-1",
      node_id = "node:molten-vm-a1-1",
      initial_role = "voter",
      fault_domain = "rack-lan-aspen1",
      address = "172.16.1.21",
      vm_subnet = "172.16.1.0/24",
      physical_host = "aspen1",
      physical_address = "192.168.1.239",
      physical_interface = "enp191s0",
      hardware = "guest on Ryzen AI MAX+ 395; virtio-blk image on ext4 NVMe; VM unit MemorySwapMax=0, MemoryMin=infinity, CPUWeight=10000, so the guest never swaps",
      co_tenancy = ["buildbot", "radicle-ci", "swarm-news", "agent-swarm"],
      probe_public_key = "59a9de212c6026170b7ad87662a8159c40d1b7da7ffde89f761ba857b56f272d",
    }
    & Guest,
    {
      member = "molten-vm-a3-1",
      node_id = "node:molten-vm-a3-1",
      initial_role = "voter",
      fault_domain = "rack-lan-aspen3",
      address = "172.16.2.21",
      vm_subnet = "172.16.2.0/24",
      physical_host = "aspen3",
      physical_address = "192.168.1.132",
      physical_interface = "eth0",
      hardware = "guest on Ryzen AI MAX+ 395 laptop; virtio-blk image on ZFS zroot, sync=standard; wired USB ethernet only; VM unit MemorySwapMax=0, MemoryMin=infinity, CPUWeight=10000, so the guest never swaps",
      co_tenancy = ["interactive-agent", "laptop", "agent-swarm"],
      probe_public_key = "83388bbd31f543ed220002cb2b32cc70105e6ee18b3f77f3bf2bf07ea79fa65f",
    }
    & Guest,
    {
      member = "molten-vm-a2-1",
      node_id = "node:molten-vm-a2-1",
      initial_role = "joining-voter",
      fault_domain = "rack-lan-aspen2",
      address = "172.16.3.21",
      vm_subnet = "172.16.3.0/24",
      physical_host = "aspen2",
      physical_address = "192.168.1.240",
      physical_interface = "enp191s0",
      hardware = "guest on Ryzen AI MAX+ 395; virtio-blk image on ext4 NVMe; VM unit MemorySwapMax=0, MemoryMin=infinity, CPUWeight=10000, so the guest never swaps",
      co_tenancy = ["compute-worker", "agent-swarm"],
      probe_public_key = "35f877733f5fd0379ad3e8637ef288d5bbaa8337837b921c567326364c9889c0",
    }
    & Guest,
  ],
  topology = {
    segment = "routed-l3-vm-subnets-over-one-l2-lan",
    lan_subnet = "192.168.1.0/24",
    routing = "each of the four physical hosts forwards for its own /24 VM subnet; static host routes across the 192.168.1.0/24 L2 LAN route each peer VM subnet via its owning physical host LAN address with zero NAT",
    nat = "none",
    membership = "dynamic-single-server-voters",
    controller = "britton-desktop",
    controller_access = "resource-protected Lattice controller on britton-desktop holding RAM-only copies of the client key and coordination operator key; keeps public control reachability to all four guests during subnet partitions",
    controller_client_public_key = "f6f8ac90497be0a4ad7e354f5560bd8c7838ff3f6c5ebc0d708b20e3245cf825",
    excluded_links = ["wan", "tailnet", "usb4", "aspen1-thunderbolt-10.10.10.0/24", "aspen3-wlan0", "vm-bridges-to-other-guests"],
  },
  placement_readback = {
    distinct_physical_hosts_required = true,
    required = true,
    independent_of_guest_endpoint_signature = true,
    mode = "host-layer-placement-readback-v1",
    verifier_sources = [
      "host-layer-cloud-hypervisor-unit-inventory",
      "host-machine-id-and-lan-interface-digest",
      "static-l3-route-next-hop-per-physical-host",
    ],
    reject_guest_signature_only = true,
    reject_same_physical_host_endpoints = true,
    reject_loopback_paths = true,
    reject_simulated_network_backends = ["patchbay", "loopback", "in-process"],
  },
  capability_scope = {
    cross_host_admissible = true,
    allowed_families = DynamicDeclaration.capability_families.cross_host,
    forbidden_families = DynamicDeclaration.capability_families.nixos_vm,
    unexecuted_row_status = "not-recorded",
  },
  evidence_classes = DynamicDeclaration.dynamic_evidence_classes,
  admissible_run_kinds = DynamicDeclaration.admissible_dynamic_run_kinds,
  rtt_bound = {
    p99_ms = 10,
    max_ms = 100,
    method = [
      "ping -c 600 -i 0.1 <peer guest> from inside each guest, per ordered member pair across all four physical hosts, idle and under campaign load",
      "ip -4 route get <peer guest> on each guest and physical host verifies the declared static route via the owning physical host LAN address",
      "aspen verify net pre-flight diagnostic (advisory only; never substitutes for physical placement readback)",
    ],
  },
  clock = {
    discipline = "kvm-clock in each guest, NTP-disciplined",
    max_offset_ms = 1000,
    usage = "grant windows only; Raft timing uses ticks; grants are backdated 60 s for skew",
  },
  failure_model = {
    dynamic-reconfiguration-3-4-3 = "single-server Raft membership reconfiguration (§4.1) from 3 initial voters (molten-vm-bd1, molten-vm-a1-1, molten-vm-a3-1) to 4 voters by adding molten-vm-a2-1 after current-term commit barrier, then shrinking back to 3 voters under active writes with at-most-one uncommitted configuration and durable (config_epoch, config_ref)",
    process-crash-and-restart = "molten-coordination.service inside a guest is SIGKILLed or stopped cleanly and restarts from that guest's durable state; unclean restarts classify before resuming coordination",
    single-member-disk-loss = "one guest loses only its Raft store and snapshots under its state root while its identity, grants, and authority stay and the surviving voters retain quorum; restarted over the empty namespace, the member fences above max reported term and votes again only after catching up through a commit at or above fence_term (distinct from vm-reboot)",
    vm-power-loss = "the Cloud Hypervisor process of a guest is killed; only flushed writes survive and the guest boots from them under receipted unclean-restart classification",
    vm-reboot = "a guest reboots cleanly and recovers from its own durable state; never substitutes for single-member-disk-loss",
    subnet-partition = "traffic between VM subnets is cut symmetrically or asymmetrically at a host forwarding path and healed within the campaign bound; no message forgery",
    durable-virtio-blk = "each guest's state lives on a virtio-blk disk honoring guest fsync flushes on ext4 NVMe (britton-desktop, aspen1, aspen2) and ZFS sync=standard (aspen3)",
    physical-host-failure = "covered as VM power loss of that host's single voter guest; one voter per physical host and distinct fault domain per host",
    no-byzantine = "every guest runs the exact candidate startup binding under declared keys and keys are honest",
    non-adversarial-clocks = "guest clocks stay within 1 s of each other",
    minority-loss-tolerance = "loss of 1 of 3 voters during 3-voter phases and loss of 1 of 4 voters during the 4-voter phase",
  },
  out_of_model = [
    "wan",
    "rtt-above-bound",
    "multi-member-disk-loss",
    "guest-image-loss",
    "host-storage-without-flush",
    "shared-physical-host",
    "vm-live-migration",
    "nat",
    "clock-attack",
    "byzantine-peer",
    "ipv6",
    "wifi",
    "physical-host-suspend",
  ],
  non_claims = [
    "single-l2-lan-with-routed-vm-subnets-only",
    "dynamic-live-raft-v1-never-admits-static-h1",
    "cross-host-rows-require-independent-physical-placement-readback",
    "never-populates-nixos-vm-capability-families",
    "never-closes-issue-19-quiescence-gates",
    "never-closes-issue-31-native-counter-external-pilot",
    "never-auto-commits-production-environment-policy",
    "cassette-replay-never-supplies-fresh-host-evidence",
    "aspen2-placeholder-key-requires-deployed-probe-amendment-before-policy-admission",
  ],
} | DynamicDeclaration.MultiHostDeclaration

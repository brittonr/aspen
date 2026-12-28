# Hermetic multi-VM NixOS dynamic qualification environment declaration for
# `live-raft-dynamic-v1` (`dynamic-environment-declaration.v1`), executed by
# `checks.nixos-vm-golden-fabric`.
#
# Four isolated QEMU NixOS VMs run on a hermetic NixOS test VLAN (`192.168.100.0/24`) inside a
# single Nix builder host (`nix-sandbox-builder`) with distinct logical fault domains, member
# identities, and deterministic Ed25519 probe/controller keys.
#
# Scope boundary:
# - Permitted to populate ONLY the `*-nixos-vm` capability families in
#   `config/capability-report/capabilities.json` that a run actually executes.
# - Strictly FORBIDS populating any `*-cross-host` family (`cross_host_admissible = false`, all
#   four `*-cross-host` families listed in `forbidden_families`).
# - Strictly segregates dev-only `patchbay`, `loopback`, and `in-process` outputs.
# - Leaves unexecuted capability rows strictly `not-recorded` and never modifies static H1.
let DynamicDeclaration = import "../dynamic-declaration.ncl" in
let Guest = {
  hypervisor = "qemu-nixos-vm",
  vm_subnet = "192.168.100.0/24",
  physical_host = "nix-sandbox-builder",
  physical_address = "192.168.100.1",
  physical_interface = "eth0",
  peer_port = 7400,
  client_port = 7600,
  public_port = 7500,
  hardware = "hermetic QEMU/KVM NixOS test VM with dedicated virtual disk and isolated network namespace",
  co_tenancy = ["nix-sandbox-builder", "hermetic-vm-test"],
}
in
{
  schema = DynamicDeclaration.schema,
  environment = "onix-local-nixos-vm-dynamic-v1",
  algorithm_profile = DynamicDeclaration.engine.algorithm_profile,
  profile_version = DynamicDeclaration.engine.profile_version,
  implementation_id = DynamicDeclaration.engine.implementation_id,
  execution_rail = "hermetic-nixos-vm",
  membership = {
    mode = "dynamic-single-server-v1",
    initial_voters = 3,
    min_voters = 3,
    max_voters = 4,
    reconfiguration_sequence = [3, 4, 3],
  },
  hosts = [
    {
      member = "vm-node-1",
      node_id = "node:vm-node-1",
      initial_role = "voter",
      fault_domain = "nixos-vm-domain-1",
      address = "192.168.100.11",
      probe_public_key = "7c9b5ab159a83146674868640fcb7a8d9f4b6828efb3d1a9ea00c80855c38210",
    }
    & Guest,
    {
      member = "vm-node-2",
      node_id = "node:vm-node-2",
      initial_role = "voter",
      fault_domain = "nixos-vm-domain-2",
      address = "192.168.100.12",
      probe_public_key = "b1688d449148ecf2ca2c023727e758253bcb54210a9ff64012b77c924fecb64e",
    }
    & Guest,
    {
      member = "vm-node-3",
      node_id = "node:vm-node-3",
      initial_role = "voter",
      fault_domain = "nixos-vm-domain-3",
      address = "192.168.100.13",
      probe_public_key = "904a042a0e781571d71ca6a0dad120ef677315dc7796d6c64dc827923333e395",
    }
    & Guest,
    {
      member = "vm-node-4",
      node_id = "node:vm-node-4",
      initial_role = "joining-voter",
      fault_domain = "nixos-vm-domain-4",
      address = "192.168.100.14",
      probe_public_key = "e8538cd441709f16f15615373f994cb05b38e37358189efd5a6ff9983f7798fa",
    }
    & Guest,
  ],
  topology = {
    segment = "hermetic-nixos-vm-vlan",
    lan_subnet = "192.168.100.0/24",
    routing = "hermetic NixOS VM test VLAN bridge connecting four isolated QEMU guests with no external network access and zero NAT",
    nat = "none",
    membership = "dynamic-single-server-voters",
    controller = "nixos-vm-test-driver",
    controller_access = "hermetic Lattice runner driving four NixOS VM guests from an empty isolated data_dir",
    controller_client_public_key = "e08542112bbd088f2a863d599c59bf058afd2de86e8f21fd1410f65d27ca2137",
    excluded_links = ["wan", "loopback", "patchbay-simulated-network", "host-physical-lan"],
  },
  placement_readback = {
    distinct_physical_hosts_required = false,
    required = false,
    independent_of_guest_endpoint_signature = false,
    mode = "hermetic-nixos-vm-local-only",
    verifier_sources = [
      "nixos-vm-test-driver-guest-manifest",
      "nixos-vm-vlan-address-binding",
    ],
    reject_guest_signature_only = true,
    reject_same_physical_host_endpoints = false,
    reject_loopback_paths = true,
    reject_simulated_network_backends = ["patchbay", "loopback", "in-process"],
  },
  capability_scope = {
    cross_host_admissible = false,
    allowed_families = DynamicDeclaration.capability_families.nixos_vm,
    forbidden_families = DynamicDeclaration.capability_families.cross_host,
    unexecuted_row_status = "not-recorded",
  },
  evidence_classes = DynamicDeclaration.dynamic_evidence_classes,
  admissible_run_kinds = DynamicDeclaration.admissible_dynamic_run_kinds,
  rtt_bound = {
    p99_ms = 25,
    max_ms = 250,
    method = [
      "in-guest ICMP probe between all four NixOS VM test VLAN peers during hermetic flake check",
      "verified non-loopback unicast bindings on 192.168.100.0/24",
    ],
  },
  clock = {
    discipline = "kvm-clock in each NixOS test VM",
    max_offset_ms = 1000,
    usage = "grant windows only; Raft timing uses logical ticks",
  },
  failure_model = {
    dynamic-reconfiguration-3-4-3 = "single-server Raft membership reconfiguration (§4.1) from 3 initial VM voters (vm-node-1..3) to 4 voters by adding vm-node-4 and shrinking back to 3 voters inside checks.nixos-vm-golden-fabric",
    process-crash-and-restart = "molten daemon process SIGKILL and restart inside a NixOS VM guest from durable guest disk",
    single-member-disk-loss = "one NixOS VM guest loses only its Raft store and snapshots while keeping its identity and keys, rebuilding via term-fence catch-up while surviving voters retain quorum (distinct from vm-reboot)",
    vm-power-loss = "hard QEMU guest crash via crash() followed by restart from persisted virtual disk image",
    vm-reboot = "clean NixOS VM guest reboot recovering durable state; never substitutes for single-member-disk-loss",
    subnet-partition = "guest-level nftables/link partition cutting peer traffic between NixOS VM guests and healing within the test bound",
    durable-virtio-blk = "QEMU virtual disk backed by ext4 inside each NixOS VM guest",
    physical-host-failure = "simulated only as single-VM crash within the hermetic NixOS test driver; never qualifies physical multi-host separation",
    no-byzantine = "all four NixOS VM guests boot from the exact candidate Nix closure under declared keys",
    non-adversarial-clocks = "VM guest clocks remain within 1 s of each other",
    minority-loss-tolerance = "loss of 1 of 3 voters during 3-voter phases and 1 of 4 voters during the 4-voter phase",
  },
  out_of_model = [
    "wan",
    "rtt-above-bound",
    "multi-member-disk-loss",
    "host-storage-without-flush",
    "vm-live-migration",
    "nat",
    "clock-attack",
    "byzantine-peer",
    "ipv6",
    "wifi",
    "cross-host-qualification",
    "physical-host-separation",
  ],
  non_claims = [
    "hermetic-single-builder-nixos-vm-rail-only",
    "strictly-forbids-cross-host-capability-families",
    "populates-only-executed-nixos-vm-families",
    "unexecuted-rows-remain-not-recorded",
    "excludes-patchbay-and-loopback-evidence",
    "dynamic-live-raft-v1-never-admits-static-h1",
    "never-closes-issue-19-quiescence-gates",
    "never-closes-issue-31-native-counter-external-pilot",
  ],
} | DynamicDeclaration.NixosVmDeclaration

# Operator decision 5 as amended (2026-11-29): the declared production environment for
# `live-raft-static-v1`. Three static voters, each an isolated Cloud Hypervisor guest on its own
# physical host and routed /24 VM subnet; the subnets reach each other over static host routes
# across the one 192.168.1.0/24 LAN, with no NAT. A policy for this environment binds
# `failure_model_ref` to the `blake3:` of this declaration's canonical JSON; the policy check
# recomputes it. Declaring the environment admits nothing: the registration still lists no policy,
# and no policy admits without a signed operator approval.
let Declaration = import "../declaration.ncl" in
let Guest = {
  hypervisor = "cloud-hypervisor",
  peer_port = 7400,
  client_port = 7600,
  public_port = 7500,
}
in
{
  schema = "molten.consensus.environment-declaration.v1",
  environment = "onix-home-lan-3vm-v1",
  algorithm_profile = "raft",
  profile_version = "live-raft-static-v1",
  implementation_id = "live-raft-static-v1",
  voters = 3,
  hosts = [
    {
      member = "molten-vm-bd1",
      node_id = "node:molten-vm-bd1",
      address = "172.16.0.10",
      vm_subnet = "172.16.0.0/24",
      physical_host = "britton-desktop",
      physical_address = "192.168.1.252",
      physical_interface = "enp13s0",
      hardware = "guest on Ryzen 9 9950X3D workstation; virtio-blk backed by ZFS datapool",
      co_tenancy = ["operator-workstation", "underclass-gateway", "campaign-controller"],
    }
    & Guest,
    {
      member = "molten-vm-a1-1",
      node_id = "node:molten-vm-a1-1",
      address = "172.16.1.10",
      vm_subnet = "172.16.1.0/24",
      physical_host = "aspen1",
      physical_address = "192.168.1.239",
      physical_interface = "enp191s0",
      hardware = "guest on Ryzen AI MAX+ 395",
      co_tenancy = ["buildbot", "radicle-ci", "swarm-news"],
    }
    & Guest,
    {
      member = "molten-vm-a3-1",
      node_id = "node:molten-vm-a3-1",
      address = "172.16.2.10",
      vm_subnet = "172.16.2.0/24",
      physical_host = "aspen3",
      physical_address = "192.168.1.132",
      physical_interface = "eth0",
      hardware = "guest on Ryzen AI MAX+ 395 laptop; virtio-blk backed by ZFS zroot; wired USB ethernet only",
      co_tenancy = ["interactive-agent", "laptop"],
    }
    & Guest,
  ],
  topology = {
    segment = "routed-l3-vm-subnets-over-one-l2-lan",
    lan_subnet = "192.168.1.0/24",
    routing = "each physical host forwards for its own VM subnet; static routes on every host send each other VM subnet via its owner's LAN address",
    nat = "none",
    membership = "static-voters",
    controller = "britton-desktop",
    controller_access = "separate system user on the britton-desktop host holding only the client key; keeps public TCP to every guest during subnet partitions",
    excluded_links = ["wan", "tailnet", "usb4", "aspen1-thunderbolt-10.10.10.0/24", "aspen3-wlan0", "vm-bridges-to-other-guests"],
  },
  rtt_bound = {
    p99_ms = 5,
    max_ms = 50,
    method = [
      "ping -c 600 -i 0.1 <peer guest> from inside each guest, per ordered member pair, idle and under campaign load",
      "ip -4 route get <peer guest> on each guest and physical host shows the declared static route via the owner's LAN address",
      "re-measured at every approval and renewal",
    ],
  },
  clock = {
    discipline = "kvm-clock in each guest, NTP-disciplined",
    max_offset_ms = 1000,
    usage = "grant and approval windows only; Raft timing uses ticks; grants are backdated 60 s for skew",
  },
  failure_model = {
    process-crash-and-restart = "the Molten service inside a guest is SIGKILLed or stopped cleanly and restarts from that guest's durable state",
    vm-power-loss = "the Cloud Hypervisor process of a guest is killed; only writes the guest saw flushed survive, and the guest restarts from them",
    vm-reboot = "a guest reboots cleanly or by reset and recovers from its own durable state",
    subnet-partition = "traffic between VM subnets is cut, symmetric or one-way, at a host's forwarding path and healed within the campaign bound; no message forgery",
    durable-virtio-blk = "each guest's state lives on a virtio-blk disk whose cache mode honours guest flushes, backed by host storage with sync enabled",
    physical-host-failure = "covered only as VM power loss of that host's one guest: one voter per host, flushes reach sync-enabled host storage, and the host's other duties are not cohort state; physical disk loss stays out of model",
    no-byzantine = "every guest runs the admitted binding under its source trust and keys are honest",
    non-adversarial-clocks = "guest clocks within 1 s of each other",
    minority-loss-tolerance = "loss of 1 of 3 voters",
  },
  out_of_model = [
    "wan",
    "rtt-above-bound",
    "membership-change",
    "disk-loss",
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
  approval_window_seconds = 2592000,
  non_claims = [
    "single-l2-lan-with-routed-vm-subnets-only",
    "static-membership-only",
    "no-disk-loss-recovery",
    "physical-host-failure-evidenced-only-as-vm-power-loss",
    "coordination-operator-key-held-by-members",
    "co-tenant-physical-hosts",
    "admission-scoped-to-onix-home-lan-3vm-v1-only",
    "collaboration-scope-and-fast-path-stay-denied",
  ],
} | Declaration.Declaration

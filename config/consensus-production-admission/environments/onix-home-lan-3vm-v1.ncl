# Operator decision 5 as amended (2026-11-29, amended again 2026-11-30 at R3): the declared
# production environment for `live-raft-static-v1`. Three static voters, each an isolated Cloud
# Hypervisor guest on its own physical host and routed /24 VM subnet; the subnets reach each other
# over static host routes across the one 192.168.1.0/24 LAN, with no NAT. A policy for this
# environment binds `failure_model_ref` to the `blake3:` of this declaration's canonical JSON; the
# policy check recomputes it. Declaring the environment admits nothing: the registration still
# lists no policy, and a policy admits only nodes running the startup source binding it names.
#
# The 2026-11-30 amendment records the deployed cohort (onix-core `molten-raft-cohort.json`): the
# guest addresses are `.21`, the guest images live on ext4 NVMe (britton-desktop, aspen1) and on
# ZFS zroot (aspen3), and the controller is the operator's account holding RAM copies of the
# client key and the coordination operator key. The RTT bound was raised after the first idle
# measurement (2026-11-30T21:36Z, 600 pings per ordered member pair): p99 0.73-7.20 ms, the pairs
# with molten-vm-bd1 at 6.8-7.2 ms; max 60.3 ms (molten-vm-a3-1 to molten-vm-bd1) and 54.9 ms
# (molten-vm-a1-1 to molten-vm-bd1). The method still requires a measurement under campaign load.
#
# The 2026-12-05 amendment records two measured environment facts the policy check cannot infer: each
# guest's Cloud Hypervisor unit reserves its memory and never swaps (onix-core
# `inventory/tags/molten-raft-cohort-host.nix`), and the four hosts share the one LAN in two halves, so
# a bulk transfer can add queueing that the RTT bound, re-measured under load before each policy, absorbs.
# The R7 amendment (`add-live-disk-loss-campaign`) moves the loss of one member's Raft state into
# the model: that member rebuilds on its own (`recover-single-member-disk-loss`). Two or more
# members losing their state at once stays out of model.
#
# The R7 key amendment (`verify-production-evidence-content`, 2026-12-02) records the deployed
# cohort's public keys, the independent source evidence verification authenticates against: each
# member's readiness probe key (onix-core `vars/per-machine/<guest>/molten-cohort-node/
# probe.entry.json`) and the controller's client key (`vars/per-machine/britton-desktop/
# molten-cohort-client/client.entry.json`).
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
  ],
  topology = {
    segment = "routed-l3-vm-subnets-over-one-l2-lan",
    lan_subnet = "192.168.1.0/24",
    routing = "each physical host forwards for its own VM subnet; static routes on every host send each other VM subnet via its owner's LAN address; the hosts share the one 192.168.1.0/24 LAN in two halves ({aspen1, aspen3} and {britton-desktop, router}), and a bulk transfer on either half can add queueing the re-measured RTT bound must absorb",
    nat = "none",
    membership = "static-voters",
    controller = "britton-desktop",
    controller_access = "operator account on the britton-desktop host holding RAM-only copies of the client key and the coordination operator key for the campaign; keeps public TCP to every guest during subnet partitions",
    controller_client_public_key = "f6f8ac90497be0a4ad7e354f5560bd8c7838ff3f6c5ebc0d708b20e3245cf825",
    excluded_links = ["wan", "tailnet", "usb4", "aspen1-thunderbolt-10.10.10.0/24", "aspen3-wlan0", "vm-bridges-to-other-guests"],
  },
  rtt_bound = {
    p99_ms = 10,
    max_ms = 100,
    method = [
      "ping -c 600 -i 0.1 <peer guest> from inside each guest, per ordered member pair, idle and under campaign load",
      "ip -4 route get <peer guest> on each guest and physical host shows the declared static route via the owner's LAN address",
      "re-measured before every policy is authored",
    ],
  },
  clock = {
    discipline = "kvm-clock in each guest, NTP-disciplined",
    max_offset_ms = 1000,
    usage = "grant windows only; Raft timing uses ticks; grants are backdated 60 s for skew",
  },
  failure_model = {
    process-crash-and-restart = "molten-coordination.service inside a guest is SIGKILLed or stopped cleanly and restarts from that guest's durable state; the node daemon molten.service restarts after an unclean stop only through its receipted classification (uncleanRestart = classify), and otherwise only after an operator classifies the interrupted run",
    single-member-disk-loss = "one guest loses only its Raft store and snapshots (ledger/coordination/fabric-durability.redb and ledger/coordination/snapshots under its state root) while its identity, grants and authority stay and the other two members keep their state; restarted over the empty namespace, molten-coordination.service rebuilds automatically with no operator step: it votes, pre-votes and acknowledges nothing until both other members have reported their terms, moves one term above the highest report, and votes again only after it has caught up through a commit of that term; meanwhile the two surviving voters retain quorum, and a second member failing during the rebuild leaves no quorum, never an unsafe one, until it returns",
    vm-power-loss = "the Cloud Hypervisor process of a guest is killed; only writes the guest saw flushed survive and the guest boots from them; its node daemon classifies the interrupted run and restarts automatically only when no control work, open job or adapter with unknown effects was pending, otherwise an operator classifies it before coordination recovers",
    vm-reboot = "a guest reboots cleanly and recovers from its own durable state; a reset without a clean shutdown is vm-power-loss",
    subnet-partition = "traffic between VM subnets is cut, symmetric or one-way, at a host's forwarding path and healed within the campaign bound; no message forgery",
    durable-virtio-blk = "each guest's state lives on a virtio-blk disk whose cache mode honours guest flushes; ext4 on NVMe (britton-desktop, aspen1) and ZFS with sync=standard (aspen3) both honour fsync",
    physical-host-failure = "covered only as VM power loss of that host's one guest, with the same node daemon classification or operator step: one voter per host, flushes reach host storage that honours fsync, and the host's other duties are not cohort state; a lost physical disk takes the guest's whole image, keys and grants included, and stays out of model (single-member-disk-loss keeps them)",
    no-byzantine = "every guest runs the admitted binding under its source trust and keys are honest",
    non-adversarial-clocks = "guest clocks within 1 s of each other",
    minority-loss-tolerance = "loss of 1 of 3 voters",
  },
  out_of_model = [
    "wan",
    "rtt-above-bound",
    "membership-change",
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
    "static-membership-only",
    "disk-loss-recovery-for-one-member-at-a-time-only",
    "physical-host-failure-evidenced-only-as-vm-power-loss",
    "coordination-operator-key-held-by-members",
    "controller-holds-coordination-operator-key-during-campaigns",
    "co-tenant-physical-hosts",
    "admission-scoped-to-onix-home-lan-3vm-v1-only",
    "collaboration-scope-and-fast-path-stay-denied",
    "bounded-resources-covers-the-coordination-unit-only",
    "register-workload-runs-start-from-an-operator-wiped-cohort",
    "stale-epoch-replay-across-cohort-incarnations-not-covered",
    "node-daemon-unclean-restart-only-when-classified",
  ],
} | Declaration.Declaration

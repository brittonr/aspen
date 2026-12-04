# Typed authoring contract for an operator's environment declaration. The declaration holds what
# the production policy record cannot: the members, the topology, the RTT bound, the clock
# assumption, the failure model and what lies outside it. A policy's `failure_model_ref` is the
# `blake3:` of the declaration's canonical JSON (`nickel export --format json`, then `jq -cSj .`),
# which `checks.consensus-production-admission-policy` and the shell loader both recompute.
#
# Members are Cloud Hypervisor guests, one per physical host, each on that host's own routed /24
# VM subnet; the subnets reach each other over static host routes across one L2 LAN, without NAT.
#
# The declaration is also the independent key source evidence is authenticated against: each
# member's readiness probe public key and the campaign controller's client public key, as the
# deployed cohort's public vars record them (`<key>.entry.json` `hex`). Bundle verification checks
# every signed readiness proof and every signed client request against these keys, never against a
# key a bundle carries.
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Contracts = import "contracts.ncl" in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let Ipv4Pattern = "^(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])(\\.(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])){3}$" in
let Ipv4 = Prelude.contract (fun value => std.is_string value && std.string.is_match Ipv4Pattern value) in
let Subnet24 = Prelude.contract (fun value => std.is_string value && std.string.is_match "^([0-9]{1,3}\\.){3}0/24$" value) in
let Port = Prelude.contract (fun value => Prelude.is_positive_integer value && value <= 65535) in
let Text = Prelude.contracts.NonEmptyString in
# An Ed25519 public key in lowercase hex, as iroh prints it.
let PublicKey = Prelude.contract (fun value => std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value) in
# Every failure class the declaration must describe, and every item it must place out of model.
# One member's lost Raft disk is in model (the member rebuilds); two or more at once are not.
let FailureClasses = [
  "process-crash-and-restart",
  "single-member-disk-loss",
  "vm-power-loss",
  "vm-reboot",
  "subnet-partition",
  "durable-virtio-blk",
  "physical-host-failure",
  "no-byzantine",
  "non-adversarial-clocks",
  "minority-loss-tolerance",
]
in
let RequiredOutOfModel = [
  "wan",
  "rtt-above-bound",
  "membership-change",
  "multi-member-disk-loss",
  "host-storage-without-flush",
  "shared-physical-host",
  "vm-live-migration",
  "nat",
  "clock-attack",
  "byzantine-peer",
  "ipv6",
  "wifi",
]
in
# Nothing the failure model describes may also be out of model, nor the unqualified `disk-loss`,
# which would leave the single-member case both in and out.
let ForbiddenOutOfModel = FailureClasses @ ["disk-loss"] in
let StaticVoterCounts = [3, 5] in
let Member = {
  member | Prelude.contracts.StableId,
  node_id | Prelude.contracts.StableId,
  address | Ipv4,
  vm_subnet | Subnet24,
  hypervisor | Exact "cloud-hypervisor",
  physical_host | Prelude.contracts.StableId,
  physical_address | Ipv4,
  physical_interface | Prelude.contracts.StableId,
  peer_port | Port,
  client_port | Port,
  public_port | Port,
  hardware | Text,
  co_tenancy | Prelude.contracts.UniqueStringArray,
  # The member's readiness probe key (onix-core `molten-cohort-node/probe.entry.json`).
  probe_public_key | PublicKey,
}
in
# A guest address lies inside its own /24 VM subnet.
let InOwnSubnet = fun host =>
  std.array.slice 0 3 (std.string.split "." host.address) == std.array.slice 0 3 (std.string.split "." host.vm_subnet)
in
let FailureModel =
  Prelude.contract (fun value =>
    std.is_record value
    && std.array.sort std.string.compare (std.record.fields value) == std.array.sort std.string.compare FailureClasses
    && std.array.all Prelude.is_non_empty_string (std.record.values value)
  )
in
let DeclarationFields = {
  schema | Exact "molten.consensus.environment-declaration.v1",
  environment | Contracts.Environment,
  algorithm_profile | Exact Contracts.Engine.algorithm_profile,
  profile_version | Exact Contracts.Engine.profile_version,
  implementation_id | Exact Contracts.Engine.implementation_id,
  voters | Prelude.contract (fun value => std.array.elem value StaticVoterCounts),
  hosts | Array Member,
  topology
    | {
      segment | Exact "routed-l3-vm-subnets-over-one-l2-lan",
      lan_subnet | Text,
      routing | Text,
      nat | Exact "none",
      membership | Exact "static-voters",
      controller | Prelude.contracts.StableId,
      controller_access | Text,
      # The controller's client key (onix-core `molten-cohort-client/client.entry.json`).
      controller_client_public_key | PublicKey,
      excluded_links | Prelude.contracts.UniqueStringArray,
    },
  rtt_bound
    | {
      p99_ms | Prelude.contracts.PositiveInteger,
      max_ms | Prelude.contracts.PositiveInteger,
      method | Prelude.contracts.NonEmptyUniqueStringArray,
    },
  clock
    | {
      discipline | Text,
      max_offset_ms | Prelude.contracts.PositiveInteger,
      usage | Text,
    },
  failure_model | FailureModel,
  out_of_model
    | Prelude.contract (fun value =>
      Prelude.distinct_strings value
      && Prelude.has_required_members RequiredOutOfModel value
      && !(std.array.any (fun item => std.array.elem item ForbiddenOutOfModel) value)
    ),
  non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
}
in
let DeclarationContract =
  std.contract.Sequence [
    DeclarationFields,
    Prelude.contract (fun declaration =>
      std.array.length declaration.hosts == declaration.voters
      && Prelude.distinct_by (fun host => host.member) declaration.hosts
      && Prelude.distinct_by (fun host => host.node_id) declaration.hosts
      && Prelude.distinct_by (fun host => host.address) declaration.hosts
      && Prelude.distinct_by (fun host => host.vm_subnet) declaration.hosts
      && Prelude.distinct_by (fun host => host.physical_host) declaration.hosts
      && Prelude.distinct_by (fun host => host.physical_address) declaration.hosts
      && Prelude.distinct_by (fun host => host.probe_public_key) declaration.hosts
      && !(std.array.any (fun host => host.probe_public_key == declaration.topology.controller_client_public_key) declaration.hosts)
      && std.array.all InOwnSubnet declaration.hosts
      && declaration.rtt_bound.p99_ms <= declaration.rtt_bound.max_ms
    )
  ]
in
{
  FailureClasses = FailureClasses,
  RequiredOutOfModel = RequiredOutOfModel,
  Declaration = DeclarationContract,
}

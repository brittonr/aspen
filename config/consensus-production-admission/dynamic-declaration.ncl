# Typed authoring contract for versioned dynamic Raft and multi-family qualification environment
# declarations (`dynamic-environment-declaration.v1`).
#
# This contract is strictly disjoint from static `declaration.ncl` (`live-raft-static-v1`, `[3, 5]`
# static voter allowlist) and never modifies or broadens static H1 admission. It defines:
# - the `molten.consensus.dynamic-environment-declaration.v1` schema for `live-raft-dynamic-v1`;
# - dedicated dynamic evidence class IDs and admissible dynamic run kinds (including
#   `dynamic-reconfiguration-3-4-3`, `partition`, `process-kill`, `vm-reboot`, and mandatory
#   `single-member-disk-loss`);
# - explicit execution-rail separation between `multi-host-lan` (four distinct physical hosts with
#   independent host-layer physical placement readback, admissible only for `*-cross-host` families)
#   and `hermetic-nixos-vm` (local multi-VM NixOS rail admissible only for executed `*-nixos-vm`
#   families and strictly forbidding every `*-cross-host` family).
#
# Exportable metadata fields serialize cleanly via `nickel export --format json`; contract values
# are marked `not_exported` so importers enforce them without breaking JSON export of this module.
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Contracts = import "contracts.ncl" in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let Ipv4Pattern = "^(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])(\\.(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])){3}$" in
let NonLoopbackIpv4 =
  Prelude.contract (fun value =>
    std.is_string value
    && std.string.is_match Ipv4Pattern value
    && !(std.string.is_match "^127\\." value)
    && value != "0.0.0.0"
  )
in
let Subnet24 =
  Prelude.contract (fun value =>
    std.is_string value
    && std.string.is_match "^(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])(\\.(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])){2}\\.0/24$" value
    && !(std.string.is_match "^127\\." value)
  )
in
let Port = Prelude.contract (fun value => Prelude.is_positive_integer value && value <= 65535) in
let Text = Prelude.contracts.NonEmptyString in
# An Ed25519 public key in lowercase hex, as iroh prints it.
let PublicKey = Prelude.contract (fun value => std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value) in

let schema_id = "molten.consensus.dynamic-environment-declaration.v1" in
let schema_short_id_value = "dynamic-environment-declaration.v1" in
let algorithm_profile_id = "raft" in
let profile_version_id = "live-raft-dynamic-v1" in
let implementation_id_value = "live-raft-dynamic-v1" in
let static_profiles_forbidden_list = ["live-raft-static-v1", "live-raft-static-5-v1"] in
let execution_rails_list = ["multi-host-lan", "hermetic-nixos-vm"] in

# Dedicated dynamic evidence classes, completely disjoint from static `PRODUCTION_EVIDENCE_CLASSES`.
let dynamic_evidence_classes_list = [
  "dynamic-separate-process-identity",
  "dynamic-reconfiguration-3-4-3",
  "dynamic-partition-recovery",
  "dynamic-process-kill-recovery",
  "dynamic-vm-reboot-recovery",
  "dynamic-single-member-disk-loss",
  "dynamic-stale-epoch-fencing",
  "dynamic-placement-readback",
  "dynamic-bounded-resources",
]
in

# Admissible dynamic run kinds consumed by `molten-harness verify-dynamic-evidence-bundle`.
let admissible_dynamic_run_kinds_list = [
  "no-fault",
  "dynamic-reconfiguration-3-4-3",
  "partition",
  "process-kill",
  "vm-reboot",
  "vm-power-loss",
  "single-member-disk-loss",
  "stale-epoch-replay",
  "placement-readback-probe",
  "resource-soak",
]
in

# Exact class -> admissible run kinds mapping. Notice `dynamic-single-member-disk-loss` admits ONLY
# `single-member-disk-loss` (never `vm-reboot`), preventing reboot-for-disk-loss substitution.
let dynamic_class_run_kinds_table = {
  dynamic-separate-process-identity = ["no-fault"],
  dynamic-reconfiguration-3-4-3 = ["dynamic-reconfiguration-3-4-3"],
  dynamic-partition-recovery = ["partition"],
  dynamic-process-kill-recovery = ["process-kill"],
  dynamic-vm-reboot-recovery = ["vm-reboot", "vm-power-loss"],
  dynamic-single-member-disk-loss = ["single-member-disk-loss"],
  dynamic-stale-epoch-fencing = ["stale-epoch-replay"],
  dynamic-placement-readback = ["placement-readback-probe"],
  dynamic-bounded-resources = ["resource-soak"],
}
in

# Exact `nixos-vm` and `cross-host` capability family IDs from
# `config/capability-report/capabilities.json`.
let nixos_vm_families_list = [
  "durable-restart-nixos-vm",
  "post-effect-uncertainty-nixos-vm",
  "frame-and-fencing-nixos-vm",
  "restore-current-admission-nixos-vm",
  "quorum-loss-and-recovery-nixos-vm",
]
in
let cross_host_families_list = [
  "durable-restart-cross-host",
  "post-effect-uncertainty-cross-host",
  "remote-frame-cross-host",
  "quorum-loss-and-recovery-cross-host",
]
in

# Every failure class a dynamic declaration must describe. Unlike static `declaration.ncl`,
# `dynamic-reconfiguration-3-4-3` is in model alongside mandatory `single-member-disk-loss`.
let failure_classes_list = [
  "dynamic-reconfiguration-3-4-3",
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
let required_out_of_model_common_list = [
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
]
in
let required_out_of_model_multi_host_list = required_out_of_model_common_list @ ["shared-physical-host"] in
let required_out_of_model_nixos_vm_list = required_out_of_model_common_list @ ["cross-host-qualification"] in
# Nothing in the dynamic failure model may also be placed out of model, nor unqualified `disk-loss`
# or `membership-change`.
let forbidden_out_of_model_list = failure_classes_list @ ["disk-loss", "membership-change"] in
let required_rejected_simulated_backends = ["patchbay", "loopback", "in-process"] in

let DynamicMember = {
  member | Prelude.contracts.StableId,
  node_id | Prelude.contracts.StableId,
  initial_role | Prelude.contract (Prelude.is_one_of ["voter", "joining-voter"]),
  fault_domain | Prelude.contracts.StableId,
  address | NonLoopbackIpv4,
  vm_subnet | Subnet24,
  hypervisor | Prelude.contract (Prelude.is_one_of ["cloud-hypervisor", "qemu-nixos-vm"]),
  physical_host | Prelude.contracts.StableId,
  physical_address | NonLoopbackIpv4,
  physical_interface | Prelude.contracts.StableId,
  peer_port | Port,
  client_port | Port,
  public_port | Port,
  hardware | Text,
  co_tenancy | Prelude.contracts.UniqueStringArray,
  # The member's readiness probe public key (Ed25519 lowercase 64-hex).
  probe_public_key | PublicKey,
}
in

# A guest address lies inside its own /24 VM subnet.
let InOwnSubnet = fun host =>
  std.array.slice 0 3 (std.string.split "." host.address) == std.array.slice 0 3 (std.string.split "." host.vm_subnet)
in

# Every adjacent step in `reconfiguration_sequence` adds or removes exactly one voter (§4.1).
let IsSingleServerSequence = fun membership =>
  let seq = membership.reconfiguration_sequence in
  let len = std.array.length seq in
  len >= 3
  && std.array.first seq == membership.initial_voters
  && std.array.elem membership.max_voters seq
  && std.array.all (fun n => n >= membership.min_voters && n <= membership.max_voters) seq
  && std.array.all
    (fun diff => diff == 1 || diff == -1)
    (std.array.generate (fun idx => std.array.at (idx + 1) seq - std.array.at idx seq) (len - 1))
in

let DisjointArrays = fun lhs rhs =>
  !(std.array.any (fun item => std.array.elem item rhs) lhs)
in

let SubsetOf = fun allowed values =>
  std.array.all (fun item => std.array.elem item allowed) values
in

let FailureModel =
  Prelude.contract (fun value =>
    std.is_record value
    && std.array.sort std.string.compare (std.record.fields value) == std.array.sort std.string.compare failure_classes_list
    && std.array.all Prelude.is_non_empty_string (std.record.values value)
  )
in

let DynamicDeclarationFields = {
  schema | Exact schema_id,
  environment | Contracts.Environment,
  algorithm_profile | Exact algorithm_profile_id,
  profile_version | Exact profile_version_id,
  implementation_id | Exact implementation_id_value,
  execution_rail | Prelude.contract (Prelude.is_one_of execution_rails_list),
  membership
    | {
      mode | Exact "dynamic-single-server-v1",
      initial_voters | Prelude.contracts.PositiveInteger,
      min_voters | Prelude.contracts.PositiveInteger,
      max_voters | Prelude.contracts.PositiveInteger,
      reconfiguration_sequence | Array Prelude.contracts.PositiveInteger,
    },
  hosts | Array DynamicMember,
  topology
    | {
      segment | Prelude.contract (Prelude.is_one_of ["routed-l3-vm-subnets-over-one-l2-lan", "hermetic-nixos-vm-vlan"]),
      lan_subnet | Text,
      routing | Text,
      nat | Exact "none",
      membership | Exact "dynamic-single-server-voters",
      controller | Prelude.contracts.StableId,
      controller_access | Text,
      # The campaign controller's client public key (Ed25519 lowercase 64-hex).
      controller_client_public_key | PublicKey,
      excluded_links | Prelude.contracts.UniqueStringArray,
    },
  placement_readback
    | {
      distinct_physical_hosts_required | Bool,
      required | Bool,
      independent_of_guest_endpoint_signature | Bool,
      mode | Prelude.contract (Prelude.is_one_of ["host-layer-placement-readback-v1", "hermetic-nixos-vm-local-only"]),
      verifier_sources | Prelude.contracts.NonEmptyUniqueStringArray,
      reject_guest_signature_only | Bool,
      reject_same_physical_host_endpoints | Bool,
      reject_loopback_paths | Bool,
      reject_simulated_network_backends | Prelude.contracts.NonEmptyUniqueStringArray,
    },
  capability_scope
    | {
      cross_host_admissible | Bool,
      allowed_families | Prelude.contracts.NonEmptyUniqueStringArray,
      forbidden_families | Prelude.contracts.NonEmptyUniqueStringArray,
      unexecuted_row_status | Exact "not-recorded",
    },
  evidence_classes | Prelude.contract (fun value => value == dynamic_evidence_classes_list),
  admissible_run_kinds | Prelude.contract (fun value => value == admissible_dynamic_run_kinds_list),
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
  out_of_model | Prelude.contracts.NonEmptyUniqueStringArray,
  non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
}
in

let MultiHostRailInvariants = fun declaration =>
  declaration.topology.segment == "routed-l3-vm-subnets-over-one-l2-lan"
  && std.array.all (fun host => host.hypervisor == "cloud-hypervisor") declaration.hosts
  && Prelude.distinct_by (fun host => host.vm_subnet) declaration.hosts
  && Prelude.distinct_by (fun host => host.physical_host) declaration.hosts
  && Prelude.distinct_by (fun host => host.physical_address) declaration.hosts
  && declaration.placement_readback.distinct_physical_hosts_required
  && declaration.placement_readback.required
  && declaration.placement_readback.independent_of_guest_endpoint_signature
  && declaration.placement_readback.mode == "host-layer-placement-readback-v1"
  && declaration.placement_readback.reject_guest_signature_only
  && declaration.placement_readback.reject_same_physical_host_endpoints
  && declaration.capability_scope.cross_host_admissible
  && SubsetOf cross_host_families_list declaration.capability_scope.allowed_families
  && Prelude.has_required_members nixos_vm_families_list declaration.capability_scope.forbidden_families
  && DisjointArrays declaration.capability_scope.allowed_families declaration.capability_scope.forbidden_families
  && Prelude.has_required_members required_out_of_model_multi_host_list declaration.out_of_model
in

let NixosVmRailInvariants = fun declaration =>
  declaration.topology.segment == "hermetic-nixos-vm-vlan"
  && std.array.all (fun host => host.hypervisor == "qemu-nixos-vm") declaration.hosts
  && !declaration.placement_readback.distinct_physical_hosts_required
  && !declaration.placement_readback.required
  && !declaration.placement_readback.independent_of_guest_endpoint_signature
  && declaration.placement_readback.mode == "hermetic-nixos-vm-local-only"
  && !declaration.capability_scope.cross_host_admissible
  && SubsetOf nixos_vm_families_list declaration.capability_scope.allowed_families
  && Prelude.has_required_members cross_host_families_list declaration.capability_scope.forbidden_families
  && DisjointArrays declaration.capability_scope.allowed_families declaration.capability_scope.forbidden_families
  && Prelude.has_required_members required_out_of_model_nixos_vm_list declaration.out_of_model
in

let declaration_contract =
  std.contract.Sequence [
    DynamicDeclarationFields,
    Prelude.contract (fun declaration =>
      let initial_voter_hosts = std.array.filter (fun host => host.initial_role == "voter") declaration.hosts in
      let rail_ok =
        if declaration.execution_rail == "multi-host-lan" then
          MultiHostRailInvariants declaration
        else
          NixosVmRailInvariants declaration
      in
      declaration.membership.min_voters >= 3
      && declaration.membership.initial_voters >= declaration.membership.min_voters
      && declaration.membership.max_voters > declaration.membership.initial_voters
      && std.array.length declaration.hosts == declaration.membership.max_voters
      && std.array.length initial_voter_hosts == declaration.membership.initial_voters
      && IsSingleServerSequence declaration.membership
      && Prelude.distinct_by (fun host => host.member) declaration.hosts
      && Prelude.distinct_by (fun host => host.node_id) declaration.hosts
      && Prelude.distinct_by (fun host => host.fault_domain) declaration.hosts
      && Prelude.distinct_by (fun host => host.address) declaration.hosts
      && Prelude.distinct_by (fun host => host.probe_public_key) declaration.hosts
      && !(std.array.any (fun host => host.probe_public_key == declaration.topology.controller_client_public_key) declaration.hosts)
      && std.array.all InOwnSubnet declaration.hosts
      && declaration.rtt_bound.p99_ms <= declaration.rtt_bound.max_ms
      && declaration.placement_readback.reject_loopback_paths
      && Prelude.has_required_members required_rejected_simulated_backends declaration.placement_readback.reject_simulated_network_backends
      && !(std.array.any (fun item => std.array.elem item forbidden_out_of_model_list) declaration.out_of_model)
      && rail_ok
    )
  ]
in

let multi_host_declaration_contract =
  std.contract.Sequence [
    declaration_contract,
    Prelude.contract (fun declaration => declaration.execution_rail == "multi-host-lan"),
  ]
in

let nixos_vm_declaration_contract =
  std.contract.Sequence [
    declaration_contract,
    Prelude.contract (fun declaration => declaration.execution_rail == "hermetic-nixos-vm"),
  ]
in

{
  schema = schema_id,
  schema_short_id = schema_short_id_value,
  engine = {
    algorithm_profile = algorithm_profile_id,
    profile_version = profile_version_id,
    implementation_id = implementation_id_value,
  },
  static_profiles_forbidden = static_profiles_forbidden_list,
  execution_rails = execution_rails_list,
  dynamic_evidence_classes = dynamic_evidence_classes_list,
  admissible_dynamic_run_kinds = admissible_dynamic_run_kinds_list,
  dynamic_class_run_kinds = dynamic_class_run_kinds_table,
  capability_families = {
    nixos_vm = nixos_vm_families_list,
    cross_host = cross_host_families_list,
  },
  failure_classes = failure_classes_list,
  required_out_of_model = {
    common = required_out_of_model_common_list,
    multi_host = required_out_of_model_multi_host_list,
    nixos_vm = required_out_of_model_nixos_vm_list,
  },
  forbidden_out_of_model = forbidden_out_of_model_list,
  Declaration | not_exported = declaration_contract,
  MultiHostDeclaration | not_exported = multi_host_declaration_contract,
  NixosVmDeclaration | not_exported = nixos_vm_declaration_contract,
}

# Typed acceleration descriptors for the default-off, production-denied consensus fast path.
# Rust mirror: crates/molten-fastpath-core/src/acceleration/blueprint.rs; admission: acceleration/compose/.
# Every field is required and no field has a default, so a descriptor cannot be silently defaulted.
# r[impl molten.consensus.fast_path_acceleration.profile]
# r[impl molten.consensus.fast_path_acceleration.nonclaims]
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Zero = 0 in
let ThreeReplicaCount = 3 in
let FiveReplicaCount = 5 in
let ClassifierVersion = 1 in
let ThreeReplicaModel = "three-replica-fastpath-hazards-v1" in
let FiveReplicaModel = "five-replica-fastpath-hazards-v1" in
# Three static voters run the live Raft base `live-raft-static-v1`; five run `live-raft-static-5-v1`.
let ThreeVoterBase = "live-raft-static-v1" in
let FiveVoterBase = "live-raft-static-5-v1" in
# Capabilities every service profile declares denied.
let DeniedCapabilities = [
  "dynamic-membership",
  "leadership-transfer",
  "byzantine-faults",
  "interactive-transactions",
  "cross-group-atomicity",
  "unsupported-command-classes",
  "unsupported-read-modes",
] in
let RequiredNonClaims = [
  "no-production-admission",
  "no-dynamic-membership",
  "no-leadership-transfer",
  "no-byzantine-tolerance",
  "no-interactive-transactions",
  "no-cross-group-atomicity",
  "no-global-ordering",
  "no-extension-semantic-proof",
  "no-performance-proof",
  "no-release-readiness",
] in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let PositiveCount = Prelude.contract (fun value =>
  std.is_number value && std.number.is_integer value && value > Zero
) in
let Always = Prelude.contract (fun value => value == true) in
let Never = Prelude.contract (fun value => value == false) in
let Subset = fun allowed => Prelude.contract (fun values =>
  std.is_array values
  && Prelude.distinct_strings values
  && std.array.all (fun value => std.array.elem value allowed) values
) in
let ConflictContract = {
  contract_ref | Prelude.contracts.StableId,
  version | Prelude.contract (Prelude.is_exact_integer ClassifierVersion),
  owner_extension_ref | Prelude.contracts.StableId,
  application_schema_ref | Prelude.contracts.StableId,
  command_schema_ref | Prelude.contracts.StableId,
  classifier | Exact "point-key-v1",
} in
let QuorumRecovery = {
  same_view_superquorum | Always,
  all_active_proposer_promises | Always,
  independent_acceleration_view | Always,
  recovery_marker_via_base_log | Always,
  recovery_before_new_view | Always,
} in
let Capabilities = {
  membership | Exact "static",
  fault_model | Exact "crash-fault",
  leadership_transfer | Never,
  interactive_transactions | Never,
  cross_group_atomicity | Never,
  command_classes | Subset ["point-read", "point-write", "point-delete"],
  read_modes | Subset ["log-ordered"],
} in
let Fallback = Prelude.contract (fun value =>
  std.is_record value
  && (
    value == { policy = "deny" }
    || (
      std.record.fields value == ["base_implementation_profile", "policy"]
      && value.policy == "original-path"
      && std.is_string value.base_implementation_profile
    )
  )
) in
let DescriptorFields = {
  schema | Exact "molten.consensus.fastpath-acceleration-descriptor.v1",
  identity | {
    acceleration_id | Prelude.contracts.StableId,
    version | PositiveCount,
  },
  generation | PositiveCount,
  base | {
    algorithm_profile | Exact "raft",
    implementation_profile | Prelude.contract (Prelude.is_one_of [ThreeVoterBase, FiveVoterBase]),
    implementation_ref | Prelude.contracts.StableId,
  },
  compatibility_cohort_ref | Prelude.contracts.StableId,
  conflict_contract | ConflictContract,
  quorum_recovery | QuorumRecovery,
  capabilities | Capabilities,
  topology | {
    replicas | Prelude.contracts.NonEmptyUniqueStringArray,
    placement_ref | Prelude.contracts.StableId,
  },
  environment | {
    environment_ref | Prelude.contracts.StableId,
    # Live and production selections are denied until the live shell and production admission exist.
    selection | Prelude.contract (Prelude.is_one_of ["pure-model", "deterministic-simulation"]),
  },
  resources | {
    max_inflight_fast_attempts | PositiveCount,
    max_recovery_set | PositiveCount,
    max_fanout_per_attempt | PositiveCount,
  },
  routing_profile_ref | Prelude.contracts.StableId,
  evidence | {
    model_profile | Prelude.contract (Prelude.is_one_of [ThreeReplicaModel, FiveReplicaModel]),
    model_run_ref | Prelude.contracts.StableId,
    conflict_fixtures_ref | Prelude.contracts.StableId,
    base_ordering_ref | Prelude.contracts.StableId,
    base_live_engine_ref | Prelude.contracts.StableId,
    simulation_ref | Prelude.contracts.StableId | optional,
  },
  enablement | Prelude.contract (Prelude.is_one_of ["disabled", "enabled"]),
  fallback | Fallback,
  rollback_posture_ref | Prelude.contracts.StableId,
  claim_profile | Exact "experimental-default-off",
  non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
} in
let expected_model = fun count =>
  if count == ThreeReplicaCount then ThreeReplicaModel else FiveReplicaModel in
let expected_base = fun count =>
  if count == ThreeReplicaCount then ThreeVoterBase else FiveVoterBase in
let DescriptorContract = std.contract.Sequence [
  DescriptorFields,
  Prelude.contract (fun descriptor =>
    let count = std.array.length descriptor.topology.replicas in
    (count == ThreeReplicaCount || count == FiveReplicaCount)
    && descriptor.evidence.model_profile == expected_model count
    && descriptor.base.implementation_profile == expected_base count
    && descriptor.resources.max_fanout_per_attempt <= count
    && Prelude.has_all descriptor.non_claims RequiredNonClaims
    && (
      descriptor.fallback.policy == "deny"
      || descriptor.fallback.base_implementation_profile == descriptor.base.implementation_profile
    )
  ),
] in
# A group manifest's acceleration selection. Only an explicit group-manifest selection is valid;
# a registry or inherited default would silently wrap the base engine.
let SelectionContract = {
  schema | Exact "molten.consensus.fastpath-acceleration-selection.v1",
  group_ref | Prelude.contracts.StableId,
  acceleration_id | Prelude.contracts.StableId,
  version | PositiveCount,
  generation | PositiveCount,
  selection_source | Exact "group-manifest",
} in
let same_members = fun left right =>
  std.array.length left == std.array.length right
  && std.array.all (fun member => std.array.elem member right) left in
# A service profile: one group manifest's explicit selection of one descriptor, bound to the live
# Raft replica profile, static membership, fencing, and placement it runs on. Rust mirror:
# crates/molten-fastpath-core/src/acceleration/compose/berth.rs.
# r[impl molten.consensus.fast_path_acceleration.compatibility]
let ServiceFields = {
  schema | Exact "molten.consensus.fastpath-acceleration-service-profile.v1",
  profile_id | Prelude.contracts.StableId,
  group_ref | Prelude.contracts.StableId,
  selection | SelectionContract,
  descriptor | DescriptorContract,
  replica | {
    implementation_profile | Prelude.contract (Prelude.is_one_of [ThreeVoterBase, FiveVoterBase]),
    replica_profile_ref | Prelude.contracts.StableId,
    group_binding_ref | Prelude.contracts.StableId,
    placement_ref | Prelude.contracts.StableId,
    fencing_ref | Prelude.contracts.StableId,
    membership | Exact "static",
    membership_ref | Prelude.contracts.StableId,
    config_epoch | PositiveCount,
    voters | Prelude.contracts.NonEmptyUniqueStringArray,
  },
  denied_capabilities | Subset DeniedCapabilities,
} in
let ServiceContract = std.contract.Sequence [
  ServiceFields,
  Prelude.contract (fun service =>
    let descriptor = service.descriptor in
    let replica = service.replica in
    service.selection.group_ref == service.group_ref
    && service.selection.acceleration_id == descriptor.identity.acceleration_id
    && service.selection.version == descriptor.identity.version
    && service.selection.generation == descriptor.generation
    && replica.implementation_profile == descriptor.base.implementation_profile
    && replica.implementation_profile == expected_base (std.array.length replica.voters)
    && replica.placement_ref == descriptor.topology.placement_ref
    && same_members replica.voters descriptor.topology.replicas
    && Prelude.has_all service.denied_capabilities DeniedCapabilities
  ),
] in
{
  Descriptor = DescriptorContract,
  Selection = SelectionContract,
  Service = ServiceContract,
  required_non_claims = RequiredNonClaims,
  denied_capabilities = DeniedCapabilities,
}

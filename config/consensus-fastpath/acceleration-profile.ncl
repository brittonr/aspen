# Default-off experimental acceleration descriptors over the live Raft base engine, and the static
# three- and five-replica service profiles that bind them to a running Raft replica.
# Every descriptor is disabled and model/simulation-scoped; none claims production admission.
# Three replicas compose with `live-raft-static-v1`; five with `live-raft-static-5-v1` (decision D2).
# r[impl molten.consensus.fast_path_acceleration.compatibility]
# r[impl molten.consensus.fast_path_acceleration.nonclaims]
let Contracts = import "acceleration-contracts.ncl" in
let ThreeReplicas = ["node-0", "node-1", "node-2"] in
let FiveReplicas = ["node-0", "node-1", "node-2", "node-3", "node-4"] in
let Generation = 1 in
let ConfigEpoch = 1 in
let InflightBound = 4 in
let RecoverySetBound = 16 in
let ThreeReplicaFanout = 3 in
let FiveReplicaFanout = 5 in
let ThreeVoterBase = "live-raft-static-v1" in
let FiveVoterBase = "live-raft-static-5-v1" in
let Common = {
  schema = "molten.consensus.fastpath-acceleration-descriptor.v1",
  identity = {
    acceleration_id = "molten-fastpath-acceleration",
    version = 1,
  },
  generation = Generation,
  conflict_contract = {
    contract_ref = "molten-kv-conflict-contract-v1",
    version = 1,
    owner_extension_ref = "molten-kv-extension",
    application_schema_ref = "molten-kv-application-v1",
    command_schema_ref = "molten-kv-command-v1",
    classifier = "point-key-v1",
  },
  quorum_recovery = {
    same_view_superquorum = true,
    all_active_proposer_promises = true,
    independent_acceleration_view = true,
    recovery_marker_via_base_log = true,
    recovery_before_new_view = true,
  },
  capabilities = {
    membership = "static",
    fault_model = "crash-fault",
    leadership_transfer = false,
    interactive_transactions = false,
    cross_group_atomicity = false,
    command_classes = ["point-read", "point-write", "point-delete"],
    read_modes = ["log-ordered"],
  },
  environment = {
    environment_ref = "loopback-experimental-v1",
    selection = "deterministic-simulation",
  },
  routing_profile_ref = "original-only-routing-v1",
  evidence = {
    model_run_ref = "archive:2026-08-24-model-consensus-fast-path-hazards",
    conflict_fixtures_ref = "molten-fastpath-core:tests:charter",
    base_ordering_ref = "archive:2026-07-24-fabric-consistency-service-runtime",
  },
  enablement = "disabled",
  rollback_posture_ref = "disable-acceleration-v1",
  claim_profile = "experimental-default-off",
  non_claims = Contracts.required_non_claims,
} in
let Resources = fun fanout => {
  max_inflight_fast_attempts = InflightBound,
  max_recovery_set = RecoverySetBound,
  max_fanout_per_attempt = fanout,
} in
# The descriptor fields that follow the exact live base a voter count runs.
let OverBase = fun implementation => {
  base = {
    algorithm_profile = "raft",
    implementation_profile = implementation,
    implementation_ref = "molten-%{implementation}",
  },
  compatibility_cohort_ref = "%{implementation}-acceleration-cohort-v1",
  fallback = {
    policy = "original-path",
    base_implementation_profile = implementation,
  },
} in
let ManifestSelection = fun group => {
  schema = "molten.consensus.fastpath-acceleration-selection.v1",
  group_ref = group,
  acceleration_id = "molten-fastpath-acceleration",
  version = 1,
  generation = Generation,
  selection_source = "group-manifest",
} in
# A service profile over one descriptor; `size` names the group, profile, and replica refs.
let Service = fun size selected => {
  schema = "molten.consensus.fastpath-acceleration-service-profile.v1",
  profile_id = "molten-kv-fastpath-%{size}-replica-service-v1",
  group_ref = "molten-kv-%{size}-replica-group",
  selection = ManifestSelection "molten-kv-%{size}-replica-group",
  descriptor = selected,
  replica = {
    implementation_profile = selected.base.implementation_profile,
    replica_profile_ref = "molten-kv-%{size}-replica-raft-profile-v1",
    group_binding_ref = "molten-kv-%{size}-replica-group-binding-v1",
    placement_ref = selected.topology.placement_ref,
    fencing_ref = "molten-kv-%{size}-replica-fencing-v1",
    membership = "static",
    membership_ref = "molten-kv-%{size}-replica-membership-v1",
    config_epoch = ConfigEpoch,
    voters = selected.topology.replicas,
  },
  denied_capabilities = Contracts.denied_capabilities,
} in
{
  three_replica | Contracts.Descriptor = Common & OverBase ThreeVoterBase & {
    topology = { replicas = ThreeReplicas, placement_ref = "static-three-replica-placement-v1" },
    resources = Resources ThreeReplicaFanout,
    evidence.model_profile = "three-replica-fastpath-hazards-v1",
    evidence.base_live_engine_ref = "archive:2026-11-28-repair-live-raft-liveness-safety-and-transport-auth",
  },
  five_replica | Contracts.Descriptor = Common & OverBase FiveVoterBase & {
    topology = { replicas = FiveReplicas, placement_ref = "static-five-replica-placement-v1" },
    resources = Resources FiveReplicaFanout,
    evidence.model_profile = "five-replica-fastpath-hazards-v1",
    evidence.base_live_engine_ref = "change:extend-live-raft-to-five-static-voters",
  },
  selection | Contracts.Selection = ManifestSelection "molten-kv-group",
  three_replica_service | Contracts.Service = Service "three" three_replica,
  five_replica_service | Contracts.Service = Service "five" five_replica,
}

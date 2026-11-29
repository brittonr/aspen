# Default-off experimental acceleration descriptors over the live Raft base engine.
# Both descriptors are disabled and model/simulation-scoped; neither claims production admission.
let Contracts = import "acceleration-contracts.ncl" in
let ThreeReplicas = ["node-0", "node-1", "node-2"] in
let FiveReplicas = ["node-0", "node-1", "node-2", "node-3", "node-4"] in
let Generation = 1 in
let InflightBound = 4 in
let RecoverySetBound = 16 in
let ThreeReplicaFanout = 3 in
let FiveReplicaFanout = 5 in
let Common = {
  schema = "molten.consensus.fastpath-acceleration-descriptor.v1",
  identity = {
    acceleration_id = "molten-fastpath-acceleration",
    version = 1,
  },
  generation = Generation,
  base = {
    algorithm_profile = "raft",
    implementation_profile = "live-raft-static-v1",
    implementation_ref = "molten-live-raft-static-v1",
  },
  compatibility_cohort_ref = "live-raft-static-v1-acceleration-cohort-v1",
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
    base_live_engine_ref = "archive:2026-11-28-repair-live-raft-liveness-safety-and-transport-auth",
  },
  enablement = "disabled",
  fallback = {
    policy = "original-path",
    base_implementation_profile = "live-raft-static-v1",
  },
  rollback_posture_ref = "disable-acceleration-v1",
  claim_profile = "experimental-default-off",
  non_claims = Contracts.required_non_claims,
} in
let Resources = fun fanout => {
  max_inflight_fast_attempts = InflightBound,
  max_recovery_set = RecoverySetBound,
  max_fanout_per_attempt = fanout,
} in
{
  three_replica | Contracts.Descriptor = Common & {
    topology = { replicas = ThreeReplicas, placement_ref = "static-three-replica-placement-v1" },
    resources = Resources ThreeReplicaFanout,
    evidence.model_profile = "three-replica-fastpath-hazards-v1",
  },
  five_replica | Contracts.Descriptor = Common & {
    topology = { replicas = FiveReplicas, placement_ref = "static-five-replica-placement-v1" },
    resources = Resources FiveReplicaFanout,
    evidence.model_profile = "five-replica-fastpath-hazards-v1",
  },
  selection | Contracts.Selection = {
    schema = "molten.consensus.fastpath-acceleration-selection.v1",
    group_ref = "molten-kv-group",
    acceleration_id = "molten-fastpath-acceleration",
    version = 1,
    generation = Generation,
    selection_source = "group-manifest",
  },
}

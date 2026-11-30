# Typed benchmark profiles for the default-off consensus fast path (task 15).
# Rust mirror: src/fabric_consistency/fastpath/bench/profile.rs; harness: fastpath/bench/.
# A profile names its environment, the four arms it compares, the workload, warm-up, duration bound,
# replica count, fault schedule, the metrics it records, and its thresholds. Every field is required
# and none has a default. The only environment is loopback and unbound, every profile is a
# non-claim, and the only threshold status is `unaccepted`: no threshold is accepted here or in code
# until an RTT-bound environment is declared (H1) and an operator accepts thresholds (H3).
# r[impl molten.consensus.fast_path_acceleration.production_admission]
# r[impl molten.consensus.fast_path_acceleration.nonclaims]
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let PermilleScale = 1000 in
let ThreeReplicaCount = 3 in
let FiveReplicaCount = 5 in
# The live base replica's durable log never compacts and holds 128 records, so one arm's warm-up,
# latency, and batch puts together stay at or below this bound.
let MaxRunPuts = 16 in
let MaxArmSeconds = 3600 in
let RequiredNonClaims = [
  "no-production-admission",
  "no-performance-proof",
  "no-reviewed-thresholds",
  "no-benefit-claim",
  "no-cross-host-claim",
  "no-rtt-bound-claim",
] in
let RequiredMetrics = [
  "latency-p50",
  "latency-p99",
  "latency-max",
  "throughput",
  "cpu",
  "memory",
  "network",
  "contention",
  "failure-recovery",
] in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let PositiveCount = Prelude.contracts.PositiveInteger in
let NonNegativeCount = Prelude.contracts.NonNegativeInteger in
let Operations = Prelude.contract (fun value =>
  Prelude.is_positive_integer value && value <= MaxRunPuts
) in
let Permille = Prelude.contract (fun value =>
  Prelude.is_integer value && value > 0 && value <= PermilleScale
) in
let Arm = fun expected_shell expected_routing => {
  shell | Exact expected_shell,
  routing_profile_ref | Exact expected_routing,
} in
let Metric = {
  name | Prelude.contract (Prelude.is_one_of RequiredMetrics),
  unit | Prelude.contracts.StableId,
  definition | Prelude.contracts.NonEmptyString,
} in
let Thresholds = {
  thresholds_ref | Prelude.contracts.StableId,
  # Operator decision H3 has not accepted any threshold; `unaccepted` is the only status.
  status | Exact "unaccepted",
  non_regression | {
    max_p99_latency_regression_permille | Permille,
    max_throughput_regression_permille | Permille,
    max_cpu_regression_permille | Permille,
    max_memory_regression_permille | Permille,
  },
  benefit | {
    min_p50_latency_improvement_permille | Permille,
  },
  failure_recovery | {
    max_recovery_millis | PositiveCount,
  },
} in
let ProfileFields = {
  schema | Exact "molten.consensus.fastpath-benchmark-profile.v1",
  identity | {
    benchmark_id | Prelude.contracts.StableId,
    version | PositiveCount,
  },
  environment | {
    kind | Exact "loopback",
    binding | Exact "unbound",
    environment_ref | Exact "loopback-experimental-v1",
    locality_ref | Exact "loopback-single-host-v1",
  },
  claim | Exact "non-claim",
  claim_profile | Exact "experimental-default-off",
  replica_count | Prelude.contract (fun value => value == ThreeReplicaCount || value == FiveReplicaCount),
  arms | {
    base | Arm "absent" "original-only-routing-v1",
    acceleration_disabled | Arm "disabled" "original-only-routing-v1",
    fixed_attempt | Arm "admitted" "fixed-attempt-diagnostic-v1",
    adaptive | Arm "adaptive" "adaptive-loopback-routing-v1" & {
      # Time-port microseconds per routing tick of the adaptive routing profile.
      tick_micros | PositiveCount,
    },
  },
  workload | {
    latency_operations | Operations,
    batch_operations | Operations,
    # Every this-many batch puts write one shared hot key, so the fast path meets conflicts.
    hot_key_every | PositiveCount,
  },
  warmup_operations | NonNegativeCount,
  duration | {
    max_arm_seconds | Prelude.contract (fun value => Prelude.is_positive_integer value && value <= MaxArmSeconds),
  },
  fault_schedule | Prelude.contract (Prelude.is_one_of ["none", "minority-partition"]),
  metrics | Array Metric,
  thresholds | Thresholds,
  non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
} in
let metric_names = fun profile => std.array.map (fun metric => metric.name) profile.metrics in
let ProfileContract = std.contract.Sequence [
  ProfileFields,
  Prelude.contract (fun profile =>
    let names = metric_names profile in
    Prelude.has_all profile.non_claims RequiredNonClaims
    && Prelude.has_all names RequiredMetrics
    && Prelude.distinct_strings names
    && std.array.length names == std.array.length RequiredMetrics
    && profile.workload.hot_key_every <= profile.workload.batch_operations
    && profile.warmup_operations + profile.workload.latency_operations + profile.workload.batch_operations
      <= MaxRunPuts
  ),
] in
{
  Profile = ProfileContract,
  required_non_claims = RequiredNonClaims,
  required_metrics = RequiredMetrics,
}

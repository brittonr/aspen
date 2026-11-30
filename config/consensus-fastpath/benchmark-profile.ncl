# Benchmark profiles for the default-off consensus fast path (task 15).
# Each profile runs the base, acceleration-disabled, fixed-attempt diagnostic, and adaptive arms on
# the distinct-process loopback cluster of the live tests (operator decision D1), one fresh cluster
# per arm. `loopback_smoke` is the CI smoke run. The live base replica's durable log never compacts
# and holds 128 records, so a run's puts stay within the contract's bound; a longer run needs log
# compaction in the live harness first. Its numbers are diagnostic only: loopback,
# environment-unbound, non-claim, and measured against a threshold set whose status is
# `unaccepted` (H1, H3).
let Contracts = import "benchmark-contracts.ncl" in
let Metrics = [
  {
    name = "latency-p50",
    unit = "microseconds",
    definition = "median client-observed latency of the sequential latency puts, from the command file written to the answer published; the harness polls state every 10 ms",
  },
  {
    name = "latency-p99",
    unit = "microseconds",
    definition = "nearest-rank 99th percentile of the same samples",
  },
  {
    name = "latency-max",
    unit = "microseconds",
    definition = "largest of the same samples",
  },
  {
    name = "throughput",
    unit = "milli-operations-per-second",
    definition = "batch puts submitted in one command divided by the time until every answer is published",
  },
  {
    name = "cpu",
    unit = "microseconds",
    definition = "user plus system CPU time of every replica process over its whole life, read from procfs before stop",
  },
  {
    name = "memory",
    unit = "kibibytes",
    definition = "largest peak resident set size (VmHWM) among the replica processes",
  },
  {
    name = "network",
    unit = "bytes",
    definition = "loopback interface transmit bytes of the network namespace over the measured phases; includes any other loopback traffic in that namespace",
  },
  {
    name = "contention",
    unit = "count",
    definition = "fast commits, classified conflicts, and fallbacks the leader's fast-path shell counted; zero without a shell",
  },
  {
    name = "failure-recovery",
    unit = "microseconds",
    definition = "from healing a minority partition to the isolated replica's base log holding the put committed during it",
  },
] in
let Common = {
  schema = "molten.consensus.fastpath-benchmark-profile.v1",
  environment = {
    kind = "loopback",
    binding = "unbound",
    environment_ref = "loopback-experimental-v1",
    locality_ref = "loopback-single-host-v1",
  },
  claim = "non-claim",
  claim_profile = "experimental-default-off",
  replica_count = 3,
  arms = {
    base = { shell = "absent", routing_profile_ref = "original-only-routing-v1" },
    acceleration_disabled = { shell = "disabled", routing_profile_ref = "original-only-routing-v1" },
    fixed_attempt = { shell = "admitted", routing_profile_ref = "fixed-attempt-diagnostic-v1" },
    adaptive = { shell = "adaptive", routing_profile_ref = "adaptive-loopback-routing-v1", tick_micros = 1000 },
  },
  fault_schedule = "minority-partition",
  metrics = Metrics,
  # Explicit, unreviewed inputs: the operator has accepted none of them (H3).
  thresholds = {
    thresholds_ref = "loopback-diagnostic-thresholds-v1",
    status = "unaccepted",
    non_regression = {
      max_p99_latency_regression_permille = 100,
      max_throughput_regression_permille = 100,
      max_cpu_regression_permille = 200,
      max_memory_regression_permille = 200,
    },
    benefit = {
      min_p50_latency_improvement_permille = 100,
    },
    failure_recovery = {
      max_recovery_millis = 5000,
    },
  },
  non_claims = Contracts.required_non_claims,
} in
{
  loopback_smoke | Contracts.Profile = Common & {
    identity = { benchmark_id = "fastpath-loopback-smoke-v1", version = 1 },
    workload = { latency_operations = 4, batch_operations = 4, hot_key_every = 2 },
    warmup_operations = 1,
    duration = { max_arm_seconds = 120 },
  },
}

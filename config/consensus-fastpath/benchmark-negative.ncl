# Negative benchmark profile fixtures. `checks.consensus-fastpath-model-profile` exports each case
# with `--field` and requires it to fail; `control` applies the same contract to the unmodified
# profile and must pass, so each failure comes from its one mutation.
# r[verify molten.consensus.fast_path_acceleration.production_admission]
# r[verify molten.consensus.fast_path_acceleration.nonclaims]
let Contracts = import "benchmark-contracts.ncl" in
let Profiles = import "benchmark-profile.ncl" in
let Smoke = Profiles.loopback_smoke in
let check = fun mutation => (Smoke & mutation) | Contracts.Profile in
let without = fun field => (std.record.remove field Smoke) | Contracts.Profile in
let without_threshold = fun field =>
  (std.record.update "thresholds" (std.record.remove field Smoke.thresholds) Smoke) | Contracts.Profile in
let without_arm = fun field =>
  (std.record.update "arms" (std.record.remove field Smoke.arms) Smoke) | Contracts.Profile in
let without_metric = fun name =>
  (std.record.update "metrics" (std.array.filter (fun metric => metric.name != name) Smoke.metrics) Smoke)
  | Contracts.Profile in
{
  control = Smoke | Contracts.Profile,
  wrong_schema = check { schema | force = "molten.consensus.fastpath-benchmark-profile.v0" },
  empty_benchmark_id = check { identity.benchmark_id | force = "" },
  zero_version = check { identity.version | force = 0 },
  accepted_thresholds = check { thresholds.status | force = "accepted" },
  defaulted_threshold_status = without_threshold "status",
  missing_benefit_threshold = without_threshold "benefit",
  zero_regression_threshold = check { thresholds.non_regression.max_p99_latency_regression_permille | force = 0 },
  regression_threshold_over_scale = check { thresholds.non_regression.max_cpu_regression_permille | force = 1001 },
  zero_recovery_threshold = check { thresholds.failure_recovery.max_recovery_millis | force = 0 },
  benefit_claim = check { claim | force = "benefit" },
  production_claim_profile = check { claim_profile | force = "production-admitted" },
  rtt_bound_environment = check { environment.kind | force = "rtt-bound" },
  bound_environment = check { environment.binding | force = "bound" },
  production_environment = check { environment.environment_ref | force = "onix-home-lan-3host-v1" },
  cross_host_locality = check { environment.locality_ref | force = "home-lan-three-host-v1" },
  dropped_non_claim = check { non_claims | force = ["no-production-admission", "no-performance-proof"] },
  four_replicas = check { replica_count | force = 4 },
  missing_base_arm = without_arm "base",
  missing_disabled_arm = without_arm "acceleration_disabled",
  missing_fixed_attempt_arm = without_arm "fixed_attempt",
  missing_adaptive_arm = without_arm "adaptive",
  base_arm_runs_a_shell = check { arms.base.shell | force = "admitted" },
  disabled_arm_admitted = check { arms.acceleration_disabled.shell | force = "admitted" },
  fixed_attempt_adaptive_route = check { arms.fixed_attempt.routing_profile_ref | force = "adaptive-loopback-routing-v1" },
  adaptive_fixed_route = check { arms.adaptive.routing_profile_ref | force = "fixed-attempt-diagnostic-v1" },
  zero_tick = check { arms.adaptive.tick_micros | force = 0 },
  zero_latency_operations = check { workload.latency_operations | force = 0 },
  unbounded_batch = check { workload.batch_operations | force = 17 },
  puts_beyond_the_live_log = check { workload.latency_operations | force = 12 },
  hot_key_beyond_batch = check { workload.hot_key_every | force = 5 },
  negative_warmup = check { warmup_operations | force = -1 },
  defaulted_warmup = without "warmup_operations",
  zero_duration = check { duration.max_arm_seconds | force = 0 },
  unbounded_duration = check { duration.max_arm_seconds | force = 3601 },
  unknown_fault_schedule = check { fault_schedule | force = "disk-loss" },
  defaulted_fault_schedule = without "fault_schedule",
  missing_network_metric = without_metric "network",
  missing_recovery_metric = without_metric "failure-recovery",
  unknown_metric = check { metrics | force = Smoke.metrics @ [{ name = "benefit", unit = "permille", definition = "claimed" }] },
  duplicate_metric = check { metrics | force = Smoke.metrics @ [std.array.first Smoke.metrics] },
}

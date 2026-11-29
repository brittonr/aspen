# Negative routing profile fixtures. `checks.consensus-fastpath-model-profile` exports each case
# with `--field` and requires it to fail; `control` and `original_only_control` apply the same
# contract to the unmodified profiles and must pass, so each failure comes from its one mutation.
# r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
let Contracts = import "routing-contracts.ncl" in
let Profiles = import "routing-profile.ncl" in
let Adaptive = Profiles.adaptive_loopback in
let Original = Profiles.original_only in
let check = fun mutation => (Adaptive & mutation) | Contracts.Profile in
let without = fun field => (std.record.remove field Adaptive.adaptive) in
let replace_adaptive = fun adaptive => (std.record.update "adaptive" adaptive Adaptive) | Contracts.Profile in
let without_window = fun field =>
  std.record.update "windows" (std.record.remove field Adaptive.adaptive.windows) Adaptive.adaptive in
{
  control = Adaptive | Contracts.Profile,
  original_only_control = Original | Contracts.Profile,
  wrong_schema = check { schema | force = "molten.consensus.fastpath-routing-profile.v0" },
  empty_routing_id = check { identity.routing_id | force = "" },
  zero_version = check { identity.version | force = 0 },
  unknown_enablement = check { enablement | force = "auto" },
  defaulted_enablement = (std.record.remove "enablement" Adaptive) | Contracts.Profile,
  unknown_mode = check { mode | force = "jetpack-heuristic" },
  adaptive_without_policy = (std.record.remove "adaptive" Adaptive) | Contracts.Profile,
  original_only_with_policy = (Original & { adaptive = Adaptive.adaptive }) | Contracts.Profile,
  claim_overreach = check { claim_profile | force = "production-admitted" },
  dropped_non_claim = check { non_claims | force = ["no-production-admission"] },
  zero_capacity = check { adaptive.telemetry_capacity | force = 0 },
  missing_window = replace_adaptive (without_window "conflict"),
  zero_window_span = check { adaptive.windows.health.span_ticks | force = 0 },
  zero_window_samples = check { adaptive.windows.latency.min_samples | force = 0 },
  window_exceeds_capacity = check { adaptive.windows.attempts.min_samples | force = 257 },
  zero_fast_attempts = check { adaptive.attempts.max_fast_attempts | force = 0 },
  probes_exceed_attempts = check { adaptive.attempts.max_probes | force = 129 },
  zero_probes = check { adaptive.attempts.max_probes | force = 0 },
  zero_probe_interval = check { adaptive.attempts.probe_interval_ticks | force = 0 },
  zero_inflight = check { adaptive.resources.max_inflight_fast_attempts | force = 0 },
  resource_over_scale = check { adaptive.resources.max_fast_resource_permille | force = 1001 },
  zero_resource = check { adaptive.resources.max_fast_resource_permille | force = 0 },
  zero_base_latency = check { adaptive.latency.min_base_latency_ticks | force = 0 },
  latency_ratio_over_scale = check { adaptive.latency.max_fast_to_base_latency_permille | force = 1001 },
  conflict_over_scale = check { adaptive.conflict.max_conflict_permille | force = 1001 },
  negative_conflict = check { adaptive.conflict.max_conflict_permille | force = -1 },
  unhealthy_at_capacity = check { adaptive.health.max_unhealthy_samples | force = 256 },
  missing_health = replace_adaptive (without "health"),
  empty_placement = check { adaptive.topology.placement_ref | force = "" },
  four_replicas = check { adaptive.topology.replica_count | force = 4 },
  empty_locality = check { adaptive.topology.locality_ref | force = "" },
  zero_lookback = check { adaptive.backoff.lookback_ticks | force = 0 },
  zero_initial_backoff = check { adaptive.backoff.initial_ticks | force = 0 },
  initial_exceeds_max_backoff = check { adaptive.backoff.initial_ticks | force = 1601 },
  zero_multiplier = check { adaptive.backoff.multiplier | force = 0 },
  missing_backoff = replace_adaptive (without "backoff"),
  inferred_health = check { adaptive.on_missing_telemetry | force = "infer-healthy" },
  defaulted_missing_policy = replace_adaptive (without "on_missing_telemetry"),
}

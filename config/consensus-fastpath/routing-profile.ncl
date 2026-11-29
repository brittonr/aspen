# Routing profiles for the default-off consensus fast path.
# `original_only` (`original-only-routing-v1`) is the only routing default: it never attempts the
# fast path. `adaptive_loopback` is a disabled, experimental profile for loopback simulation and
# benchmarks; its thresholds are unreviewed explicit inputs, not accepted policy (operator H3).
# Ticks are caller-supplied logical ticks; the routing core never reads a clock.
let Contracts = import "routing-contracts.ncl" in
let Common = {
  schema = "molten.consensus.fastpath-routing-profile.v1",
  claim_profile = "experimental-default-off",
  non_claims = Contracts.required_non_claims,
} in
let TelemetryCapacity = 256 in
let WindowSpanTicks = 1000 in
let MinSamples = 8 in
let Window = { span_ticks = WindowSpanTicks, min_samples = MinSamples } in
{
  original_only | Contracts.Profile = Common & {
    identity = { routing_id = "original-only-routing-v1", version = 1 },
    enablement = "enabled",
    mode = "original-only",
  },
  adaptive_loopback | Contracts.Profile = Common & {
    identity = { routing_id = "adaptive-loopback-routing-v1", version = 1 },
    enablement = "disabled",
    mode = "adaptive",
    adaptive = {
      telemetry_capacity = TelemetryCapacity,
      windows = {
        health = Window,
        latency = Window,
        conflict = Window,
        resource = Window,
        attempts = Window,
      },
      attempts = {
        max_fast_attempts = 128,
        max_probes = 4,
        probe_interval_ticks = 100,
      },
      resources = {
        max_inflight_fast_attempts = 4,
        max_fast_resource_permille = 800,
      },
      latency = {
        min_base_latency_ticks = 2,
        max_fast_to_base_latency_permille = 900,
      },
      conflict = {
        max_conflict_permille = 50,
      },
      health = {
        max_unhealthy_samples = 0,
      },
      topology = {
        placement_ref = "static-three-replica-placement-v1",
        replica_count = 3,
        locality_ref = "loopback-single-host-v1",
      },
      backoff = {
        lookback_ticks = WindowSpanTicks,
        initial_ticks = 100,
        max_ticks = 1600,
        multiplier = 2,
      },
      on_missing_telemetry = "original-only",
    },
  },
}

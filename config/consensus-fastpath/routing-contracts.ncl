# Typed adaptive routing profiles for the default-off consensus fast path.
# Rust mirror: crates/molten-fastpath-core/src/acceleration/helm/course.rs; decision core: acceleration/helm/mod.rs.
# Every field is required and no field has a default: windows, attempt and probe bounds, resource,
# latency, conflict and health thresholds, topology inputs, and backoff are named and reviewed here,
# never hidden in code. An adaptive profile names its thresholds explicitly; none is accepted yet.
# r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let Zero = 0 in
let PermilleScale = 1000 in
let ThreeReplicaCount = 3 in
let FiveReplicaCount = 5 in
let RequiredNonClaims = [
  "no-production-admission",
  "no-performance-proof",
  "no-reviewed-thresholds",
] in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let PositiveCount = Prelude.contracts.PositiveInteger in
let NonNegativeCount = Prelude.contracts.NonNegativeInteger in
let Permille = fun minimum => Prelude.contract (fun value =>
  Prelude.is_integer value && value >= minimum && value <= PermilleScale
) in
let ReplicaCount = Prelude.contract (fun value =>
  value == ThreeReplicaCount || value == FiveReplicaCount
) in
let Window = {
  span_ticks | PositiveCount,
  min_samples | PositiveCount,
} in
let Windows = {
  health | Window,
  latency | Window,
  conflict | Window,
  resource | Window,
  attempts | Window,
} in
let AdaptiveFields = {
  telemetry_capacity | PositiveCount,
  windows | Windows,
  attempts | {
    max_fast_attempts | PositiveCount,
    max_probes | PositiveCount,
    probe_interval_ticks | PositiveCount,
  },
  resources | {
    max_inflight_fast_attempts | PositiveCount,
    max_fast_resource_permille | Permille 1,
  },
  latency | {
    min_base_latency_ticks | PositiveCount,
    max_fast_to_base_latency_permille | Permille 1,
  },
  conflict | {
    max_conflict_permille | Permille Zero,
  },
  health | {
    max_unhealthy_samples | NonNegativeCount,
  },
  topology | {
    placement_ref | Prelude.contracts.StableId,
    replica_count | ReplicaCount,
    locality_ref | Prelude.contracts.StableId,
  },
  backoff | {
    lookback_ticks | PositiveCount,
    initial_ticks | PositiveCount,
    max_ticks | PositiveCount,
    multiplier | PositiveCount,
  },
  on_missing_telemetry | Prelude.contract (Prelude.is_one_of ["original-only", "deny"]),
} in
let window_fits = fun capacity window => window.min_samples <= capacity in
let AdaptiveContract = std.contract.Sequence [
  AdaptiveFields,
  Prelude.contract (fun adaptive =>
    let capacity = adaptive.telemetry_capacity in
    std.array.all (window_fits capacity) (std.record.values adaptive.windows)
    && adaptive.attempts.max_probes <= adaptive.attempts.max_fast_attempts
    && adaptive.health.max_unhealthy_samples < capacity
    && adaptive.backoff.initial_ticks <= adaptive.backoff.max_ticks
  ),
] in
let ProfileFields = {
  schema | Exact "molten.consensus.fastpath-routing-profile.v1",
  identity | {
    routing_id | Prelude.contracts.StableId,
    version | PositiveCount,
  },
  enablement | Prelude.contract (Prelude.is_one_of ["disabled", "enabled"]),
  mode | Prelude.contract (Prelude.is_one_of ["original-only", "adaptive"]),
  adaptive | AdaptiveContract | optional,
  claim_profile | Exact "experimental-default-off",
  non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
} in
# An original-only profile carries no adaptive block; an adaptive profile must carry one.
let ProfileContract = std.contract.Sequence [
  ProfileFields,
  Prelude.contract (fun profile =>
    (profile.mode == "adaptive") == (std.record.has_field "adaptive" profile)
    && Prelude.has_all profile.non_claims RequiredNonClaims
  ),
] in
{
  Profile = ProfileContract,
  required_non_claims = RequiredNonClaims,
}

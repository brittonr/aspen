//! Typed routing profiles: the Rust mirror of `config/consensus-fastpath/routing-contracts.ncl`.
//!
//! Every window, bound, threshold, topology input, and backoff rule is a named profile field;
//! [`validate`] rejects any profile the Nickel contract rejects, so the routing core never runs on
//! an unbounded or silently defaulted policy.

mod constants {
    pub const ROUTING_PROFILE_SCHEMA: &str = "molten.consensus.fastpath-routing-profile.v1";
    /// The only routing default: every operation takes the original path.
    pub const ORIGINAL_ONLY_ROUTING_REF: &str = "original-only-routing-v1";
    /// Resource, latency-ratio, and conflict thresholds are fractions in thousandths.
    pub const PERMILLE_SCALE: u32 = 1000;
}

pub use self::constants::*;

const THREE_REPLICAS: u32 = 3;
const FIVE_REPLICAS: u32 = 5;
const REQUIRED_NON_CLAIMS: [&str; 3] = [
    "no-production-admission",
    "no-performance-proof",
    "no-reviewed-thresholds",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingIdentity {
    pub routing_id: alloc::string::String,
    pub version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingEnablement {
    Disabled,
    Enabled,
}

/// What routing does when required health, resource, or base-latency telemetry is stale or absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MissingTelemetryPolicy {
    OriginalOnly,
    Deny,
}

mod tuning {
    /// A named observation window: samples younger than `span_ticks` count, and fewer than
    /// `min_samples` of them is missing telemetry.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ObservationWindow {
        pub span_ticks: u64,
        pub min_samples: u32,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ObservationWindows {
        pub health: ObservationWindow,
        pub latency: ObservationWindow,
        pub conflict: ObservationWindow,
        pub resource: ObservationWindow,
        pub attempts: ObservationWindow,
    }

    /// Fast attempts and probes allowed per attempt window, and the minimum spacing of probes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AttemptBounds {
        pub max_fast_attempts: u32,
        pub max_probes: u32,
        pub probe_spacing_ticks: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ResourceThresholds {
        pub max_inflight_fast_attempts: u32,
        pub max_fast_resource_permille: u32,
    }

    /// The fast path is worth attempting only when base latency reaches `min_base_rtt_ticks` and
    /// the fast path's mean latency stays within `max_fast_to_base_permille` of the base's.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LatencyThresholds {
        pub min_base_rtt_ticks: u64,
        pub max_fast_to_base_permille: u32,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ConflictThresholds {
        pub max_conflict_permille: u32,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct HealthRequirements {
        pub max_unhealthy_samples: u32,
    }

    /// The declared topology the telemetry must have been gathered on.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TopologyInputs {
        pub placement_ref: alloc::string::String,
        pub replica_count: u32,
        pub locality_ref: alloc::string::String,
    }

    /// Each saturation sample within `lookback_ticks` multiplies the backoff, from `initial_ticks`
    /// up to `max_ticks`, after the latest saturation sample.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct BackoffPolicy {
        pub lookback_ticks: u64,
        pub initial_ticks: u64,
        pub max_ticks: u64,
        pub multiplier: u32,
    }
}

pub use self::tuning::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptivePolicy {
    pub telemetry_slots: u32,
    pub windows: ObservationWindows,
    pub attempts: AttemptBounds,
    pub resources: ResourceThresholds,
    pub latency: LatencyThresholds,
    pub conflict: ConflictThresholds,
    pub health: HealthRequirements,
    pub topology: TopologyInputs,
    pub backoff: BackoffPolicy,
    pub on_missing_telemetry: MissingTelemetryPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RoutingPolicy {
    OriginalOnly,
    Adaptive(alloc::boxed::Box<AdaptivePolicy>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingProfile {
    pub schema: alloc::string::String,
    pub identity: RoutingIdentity,
    pub enablement: RoutingEnablement,
    pub policy: RoutingPolicy,
    pub claim_profile: alloc::string::String,
    pub non_claims: alloc::collections::BTreeSet<alloc::string::String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RoutingIssue {
    ClaimOverreach,
    EmptyField(&'static str),
    MissingNonClaim,
    /// The named field is zero, outside its scale, or inconsistent with a sibling bound.
    OutOfRange(&'static str),
    /// A caller tick moved backwards.
    TickRegressed,
    UnsupportedSchema,
}

impl core::fmt::Display for RoutingIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ClaimOverreach => formatter.write_str("claim-overreach"),
            Self::EmptyField(field) => write!(formatter, "empty-field:{field}"),
            Self::MissingNonClaim => formatter.write_str("missing-non-claim"),
            Self::OutOfRange(field) => write!(formatter, "out-of-range:{field}"),
            Self::TickRegressed => formatter.write_str("tick-regressed"),
            Self::UnsupportedSchema => formatter.write_str("unsupported-schema"),
        }
    }
}

impl core::error::Error for RoutingIssue {}

/// The default routing profile: enabled, original-only, with the required non-claims.
pub fn original_only_profile() -> RoutingProfile {
    RoutingProfile {
        schema: ROUTING_PROFILE_SCHEMA.into(),
        identity: RoutingIdentity {
            routing_id: ORIGINAL_ONLY_ROUTING_REF.into(),
            version: 1,
        },
        enablement: RoutingEnablement::Enabled,
        policy: RoutingPolicy::OriginalOnly,
        claim_profile: crate::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM.into(),
        non_claims: REQUIRED_NON_CLAIMS.iter().map(|claim| (*claim).into()).collect(),
    }
}

fn require(holds: bool, issue: RoutingIssue) -> Result<(), RoutingIssue> {
    if holds { Ok(()) } else { Err(issue) }
}

// r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
pub fn validate(profile: &RoutingProfile) -> Result<(), RoutingIssue> {
    require(profile.schema == ROUTING_PROFILE_SCHEMA, RoutingIssue::UnsupportedSchema)?;
    require(!profile.identity.routing_id.is_empty(), RoutingIssue::EmptyField("routing_id"))?;
    require(profile.identity.version > 0, RoutingIssue::OutOfRange("version"))?;
    let is_experimental = profile.claim_profile == crate::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM;
    require(is_experimental, RoutingIssue::ClaimOverreach)?;
    let has_non_claims = REQUIRED_NON_CLAIMS.iter().all(|claim| profile.non_claims.contains(*claim));
    require(has_non_claims, RoutingIssue::MissingNonClaim)?;
    match &profile.policy {
        RoutingPolicy::OriginalOnly => Ok(()),
        RoutingPolicy::Adaptive(adaptive) => validate_adaptive(adaptive),
    }
}

fn validate_adaptive(policy: &AdaptivePolicy) -> Result<(), RoutingIssue> {
    let slots = policy.telemetry_slots;
    require(slots > 0, RoutingIssue::OutOfRange("telemetry_capacity"))?;
    let windows = &policy.windows;
    for (name, window) in [
        ("windows.health", windows.health),
        ("windows.latency", windows.latency),
        ("windows.conflict", windows.conflict),
        ("windows.resource", windows.resource),
        ("windows.attempts", windows.attempts),
    ] {
        let is_bounded = window.span_ticks > 0 && (1..=slots).contains(&window.min_samples);
        require(is_bounded, RoutingIssue::OutOfRange(name))?;
    }
    validate_bounds(policy)?;
    validate_topology(&policy.topology)?;
    validate_backoff(&policy.backoff)
}

fn validate_bounds(policy: &AdaptivePolicy) -> Result<(), RoutingIssue> {
    let attempts = &policy.attempts;
    require(attempts.max_fast_attempts > 0, RoutingIssue::OutOfRange("attempts.max_fast_attempts"))?;
    let is_probe_bounded = (1..=attempts.max_fast_attempts).contains(&attempts.max_probes);
    require(is_probe_bounded, RoutingIssue::OutOfRange("attempts.max_probes"))?;
    require(attempts.probe_spacing_ticks > 0, RoutingIssue::OutOfRange("attempts.probe_interval_ticks"))?;
    let is_inflight_bounded = policy.resources.max_inflight_fast_attempts > 0;
    require(is_inflight_bounded, RoutingIssue::OutOfRange("resources.max_inflight_fast_attempts"))?;
    let is_resource_scaled = (1..=PERMILLE_SCALE).contains(&policy.resources.max_fast_resource_permille);
    require(is_resource_scaled, RoutingIssue::OutOfRange("resources.max_fast_resource_permille"))?;
    let is_base_latency_declared = policy.latency.min_base_rtt_ticks > 0;
    require(is_base_latency_declared, RoutingIssue::OutOfRange("latency.min_base_latency_ticks"))?;
    let is_ratio_scaled = (1..=PERMILLE_SCALE).contains(&policy.latency.max_fast_to_base_permille);
    require(is_ratio_scaled, RoutingIssue::OutOfRange("latency.max_fast_to_base_latency_permille"))?;
    let is_conflict_scaled = policy.conflict.max_conflict_permille <= PERMILLE_SCALE;
    require(is_conflict_scaled, RoutingIssue::OutOfRange("conflict.max_conflict_permille"))?;
    let is_unhealthy_bounded = policy.health.max_unhealthy_samples < policy.telemetry_slots;
    require(is_unhealthy_bounded, RoutingIssue::OutOfRange("health.max_unhealthy_samples"))
}

fn validate_topology(topology: &TopologyInputs) -> Result<(), RoutingIssue> {
    require(!topology.placement_ref.is_empty(), RoutingIssue::EmptyField("topology.placement_ref"))?;
    let is_supported_count = matches!(topology.replica_count, THREE_REPLICAS | FIVE_REPLICAS);
    require(is_supported_count, RoutingIssue::OutOfRange("topology.replica_count"))?;
    require(!topology.locality_ref.is_empty(), RoutingIssue::EmptyField("topology.locality_ref"))
}

fn validate_backoff(backoff: &BackoffPolicy) -> Result<(), RoutingIssue> {
    require(backoff.lookback_ticks > 0, RoutingIssue::OutOfRange("backoff.lookback_ticks"))?;
    require(backoff.initial_ticks > 0, RoutingIssue::OutOfRange("backoff.initial_ticks"))?;
    let is_ordered = backoff.initial_ticks <= backoff.max_ticks;
    require(is_ordered, RoutingIssue::OutOfRange("backoff.max_ticks"))?;
    require(backoff.multiplier > 0, RoutingIssue::OutOfRange("backoff.multiplier"))
}

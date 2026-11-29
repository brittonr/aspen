//! Profile validation: one negative mutation per profile field, each paired with a positive
//! boundary value that still validates, mirroring `config/consensus-fastpath/routing-negative.ncl`.

type Issue = super::Issue;
type Mutation = fn(&mut super::Adaptive);
type ProfileMutation = fn(&mut super::Profile);

fn validate(profile: &super::Profile) -> Result<(), Issue> {
    crate::acceleration::helm::course::validate(profile)
}

const NEGATIVE_POLICY: [(Issue, Mutation); 25] = [
    (Issue::OutOfRange("telemetry_capacity"), |policy| policy.telemetry_capacity = 0),
    (Issue::OutOfRange("windows.health"), |policy| policy.windows.health.span_ticks = 0),
    (Issue::OutOfRange("windows.latency"), |policy| policy.windows.latency.min_samples = 0),
    (Issue::OutOfRange("windows.conflict"), |policy| {
        policy.windows.conflict.min_samples = super::CAPACITY + 1;
    }),
    (Issue::OutOfRange("windows.resource"), |policy| policy.windows.resource.span_ticks = 0),
    (Issue::OutOfRange("windows.attempts"), |policy| policy.windows.attempts.min_samples = 0),
    (Issue::OutOfRange("attempts.max_fast_attempts"), |policy| policy.attempts.max_fast_attempts = 0),
    (Issue::OutOfRange("attempts.max_probes"), |policy| policy.attempts.max_probes = 0),
    (Issue::OutOfRange("attempts.max_probes"), |policy| {
        policy.attempts.max_probes = policy.attempts.max_fast_attempts + 1;
    }),
    (Issue::OutOfRange("attempts.probe_interval_ticks"), |policy| {
        policy.attempts.probe_interval_ticks = 0
    }),
    (Issue::OutOfRange("resources.max_inflight_fast_attempts"), |policy| {
        policy.resources.max_inflight_fast_attempts = 0;
    }),
    (Issue::OutOfRange("resources.max_fast_resource_permille"), |policy| {
        policy.resources.max_fast_resource_permille = 0;
    }),
    (Issue::OutOfRange("resources.max_fast_resource_permille"), |policy| {
        policy.resources.max_fast_resource_permille = 1001;
    }),
    (Issue::OutOfRange("latency.min_base_latency_ticks"), |policy| {
        policy.latency.min_base_latency_ticks = 0
    }),
    (Issue::OutOfRange("latency.max_fast_to_base_latency_permille"), |policy| {
        policy.latency.max_fast_to_base_latency_permille = 0;
    }),
    (Issue::OutOfRange("latency.max_fast_to_base_latency_permille"), |policy| {
        policy.latency.max_fast_to_base_latency_permille = 1001;
    }),
    (Issue::OutOfRange("conflict.max_conflict_permille"), |policy| {
        policy.conflict.max_conflict_permille = 1001
    }),
    (Issue::OutOfRange("health.max_unhealthy_samples"), |policy| {
        policy.health.max_unhealthy_samples = super::CAPACITY;
    }),
    (Issue::EmptyField("topology.placement_ref"), |policy| policy.topology.placement_ref.clear()),
    (Issue::OutOfRange("topology.replica_count"), |policy| policy.topology.replica_count = 4),
    (Issue::EmptyField("topology.locality_ref"), |policy| policy.topology.locality_ref.clear()),
    (Issue::OutOfRange("backoff.lookback_ticks"), |policy| policy.backoff.lookback_ticks = 0),
    (Issue::OutOfRange("backoff.initial_ticks"), |policy| policy.backoff.initial_ticks = 0),
    (Issue::OutOfRange("backoff.max_ticks"), |policy| {
        policy.backoff.max_ticks = policy.backoff.initial_ticks - 1
    }),
    (Issue::OutOfRange("backoff.multiplier"), |policy| policy.backoff.multiplier = 0),
];

const POSITIVE_BOUNDARIES: [Mutation; 13] = [
    |policy| policy.windows.health.min_samples = super::CAPACITY,
    |policy| policy.windows.latency.span_ticks = 1,
    |policy| policy.attempts.max_probes = policy.attempts.max_fast_attempts,
    |policy| policy.attempts.probe_interval_ticks = 1,
    |policy| policy.resources.max_fast_resource_permille = 1000,
    |policy| policy.latency.min_base_latency_ticks = 1,
    |policy| policy.latency.max_fast_to_base_latency_permille = 1000,
    |policy| policy.conflict.max_conflict_permille = 0,
    |policy| policy.conflict.max_conflict_permille = 1000,
    |policy| policy.health.max_unhealthy_samples = super::CAPACITY - 1,
    |policy| policy.topology.replica_count = 5,
    |policy| policy.backoff.max_ticks = policy.backoff.initial_ticks,
    |policy| policy.backoff.multiplier = 1,
];

const NEGATIVE_PROFILE: [(Issue, ProfileMutation); 5] = [
    (Issue::UnsupportedSchema, |profile| {
        profile.schema = "molten.consensus.fastpath-routing-profile.v0".to_owned();
    }),
    (Issue::EmptyField("routing_id"), |profile| profile.identity.routing_id.clear()),
    (Issue::OutOfRange("version"), |profile| profile.identity.version = 0),
    (Issue::ClaimOverreach, |profile| profile.claim_profile = "production-admitted".to_owned()),
    (Issue::MissingNonClaim, |profile| {
        profile.non_claims.remove("no-reviewed-thresholds");
    }),
];

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn unmodified_profiles_validate() {
    assert_eq!(validate(&super::profile()), Ok(()));
    assert_eq!(validate(&crate::acceleration::helm::course::original_only_profile()), Ok(()));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn each_policy_field_rejects_its_invalid_value() {
    for (issue, mutation) in NEGATIVE_POLICY {
        assert_eq!(validate(&super::with_policy(mutation)), Err(issue), "{issue}");
    }
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn each_policy_field_accepts_its_boundary_value() {
    for (index, mutation) in POSITIVE_BOUNDARIES.into_iter().enumerate() {
        assert_eq!(validate(&super::with_policy(mutation)), Ok(()), "boundary {index}");
    }
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn each_identity_and_claim_field_rejects_its_invalid_value() {
    for (issue, mutation) in NEGATIVE_PROFILE {
        let mut profile = super::profile();
        mutation(&mut profile);
        assert_eq!(validate(&profile), Err(issue), "{issue}");
    }
}

/// An invalid profile denies routing outright instead of falling back to any implied default.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn invalid_adaptive_policy_denies() {
    let invalid = super::with_policy(|policy| policy.telemetry_capacity = 0);
    let issue = Issue::OutOfRange("telemetry_capacity");
    assert_eq!(
        super::decide(&invalid, &super::healthy_window()),
        super::denied(super::Reason::InvalidProfile(issue))
    );
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn routing_rejections_name_their_family() {
    let rejection = crate::Rejection::from(Issue::OutOfRange("backoff.multiplier"));
    assert_eq!(rejection.to_string(), "routing-profile:out-of-range:backoff.multiplier");
    assert_eq!(crate::Rejection::from(Issue::TickRegressed).to_string(), "routing-profile:tick-regressed");
}

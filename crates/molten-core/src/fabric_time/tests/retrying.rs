use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn retry_plans_are_bounded_and_jitter_explicit() {
    let profile = profile();
    let policy = RetryPolicy {
        maximum_attempts: RETRY_ATTEMPTS,
        base_backoff_ticks: RETRY_BASE,
        maximum_backoff_ticks: RETRY_MAX,
        backoff: RetryBackoff::Exponential,
        jitter: RetryJitter::Bounded {
            maximum_ticks: RETRY_JITTER,
        },
    };
    let now = virtual_time(0);
    let plan = plan_retry(&profile, RetryInput {
        entropy_jitter_ticks: Some(RETRY_JITTER),
        ..retry_input("retry.test", &now, RETRY_ATTEMPT, policy)
    })
    .expect("retry plan");
    assert_eq!(plan.delay.ticks, EXPECTED_RETRY_DELAY);
    assert!(matches!(
        plan_retry(&profile, RetryInput {
            entropy_jitter_ticks: Some(RETRY_JITTER),
            ..retry_input("retry.test", &now, RETRY_ATTEMPTS, policy)
        }),
        Err(DeadlineLeaseError::RetryExhausted { .. })
    ));
}

// r[verify molten.audit_f12.saturation]
// r[verify molten.audit_f12.bounds]
#[test]
fn retry_exponential_delay_saturates_at_arithmetic_boundaries() {
    const ORDINARY_ATTEMPT: u64 = 3;
    const ORDINARY_DELAY: u64 = 16;
    let policy = exponential_retry_policy();
    let now = virtual_time(0);
    let cases = [
        (0, AUDIT_RETRY_BASE),
        (ORDINARY_ATTEMPT, ORDINARY_DELAY),
        (AUDIT_SATURATION_ATTEMPT, PROFILE_LIMIT),
        (u64::from(u64::BITS), PROFILE_LIMIT),
        (u64::from(u32::MAX) + 1, PROFILE_LIMIT),
        (u64::MAX - 1, PROFILE_LIMIT),
    ];
    for (attempt, expected) in cases {
        let plan =
            plan_retry(&profile(), retry_input("retry.boundary", &now, attempt, policy)).expect("admitted retry");
        assert_eq!(plan.delay.ticks, expected, "attempt {attempt}");
        assert_eq!(plan.deadline.target.ticks(), expected);
    }
    assert_eq!(
        plan_retry(&profile(), retry_input("retry.boundary", &now, u64::MAX, policy)),
        Err(DeadlineLeaseError::RetryExhausted {
            attempt: u64::MAX,
            maximum: u64::MAX
        }),
    );
}

// r[verify molten.audit_f12.saturation]
// r[verify molten.audit_f12.bounds]
#[test]
fn retry_exponential_matches_a_wide_integer_reference() {
    let now = virtual_time(0);
    for base_backoff_ticks in 1..=PROFILE_LIMIT {
        let policy = RetryPolicy {
            base_backoff_ticks,
            ..exponential_retry_policy()
        };
        for attempt in 0..=u64::BITS {
            let multiplier = 1_u128.checked_shl(attempt).expect("bounded reference shift");
            let product = u128::from(base_backoff_ticks).checked_mul(multiplier).expect("bounded reference product");
            let capped = product.min(u128::from(policy.maximum_backoff_ticks));
            let expected = u64::try_from(capped).expect("capped reference fits the delay type");
            let plan = plan_retry(&profile(), retry_input("retry.reference", &now, u64::from(attempt), policy))
                .expect("admitted reference retry");
            assert_eq!(plan.delay.ticks, expected, "base {base_backoff_ticks}, attempt {attempt}");
            assert_eq!(plan.deadline.target.ticks(), expected);
        }
    }
}

// r[verify molten.audit_f12.compatibility]
#[test]
fn retry_caps_valid_jitter_after_saturation() {
    let policy = RetryPolicy {
        jitter: RetryJitter::Bounded {
            maximum_ticks: RETRY_JITTER,
        },
        ..exponential_retry_policy()
    };
    let now = virtual_time(DEADLINE_TICKS);
    let plan = plan_retry(&profile(), RetryInput {
        entropy_jitter_ticks: Some(RETRY_JITTER),
        ..retry_input("retry.jitter", &now, AUDIT_SATURATION_ATTEMPT, policy)
    })
    .expect("admitted jitter after saturation");
    assert_eq!(plan.delay.ticks, PROFILE_LIMIT);
    assert_eq!(plan.deadline.target.ticks(), DEADLINE_TICKS + PROFILE_LIMIT);
    assert_eq!(plan.jitter_ticks, RETRY_JITTER);
}

// r[verify molten.audit_f12.compatibility]
#[test]
fn retry_rejects_jitter_addition_overflow_before_the_cap() {
    let policy = RetryPolicy {
        jitter: RetryJitter::Bounded {
            maximum_ticks: u64::MAX,
        },
        ..exponential_retry_policy()
    };
    let now = virtual_time(DEADLINE_TICKS);
    assert_eq!(
        plan_retry(&profile(), RetryInput {
            entropy_jitter_ticks: Some(u64::MAX),
            ..retry_input("retry.jitter", &now, AUDIT_SATURATION_ATTEMPT, policy)
        }),
        Err(DeadlineLeaseError::Overflow)
    );
    assert_eq!(now, virtual_time(DEADLINE_TICKS));
}

// r[verify molten.audit_f12.compatibility]
#[test]
fn retry_fixed_delay_and_rejections_remain_exact() {
    let profile = profile();
    let policy = RetryPolicy {
        maximum_attempts: u64::MAX,
        base_backoff_ticks: RETRY_BASE,
        maximum_backoff_ticks: RETRY_MAX,
        backoff: RetryBackoff::Fixed,
        jitter: RetryJitter::None,
    };
    let now = virtual_time(DEADLINE_TICKS);
    for attempt in [0, RETRY_ATTEMPT, u64::MAX - 1] {
        let plan = plan_retry(&profile, retry_input("retry.fixed", &now, attempt, policy)).expect("fixed retry");
        assert_eq!(plan.delay.ticks, RETRY_BASE);
        assert_eq!(plan.deadline.target.ticks(), DEADLINE_TICKS + RETRY_BASE);
    }
    let fixed = retry_input("retry.fixed", &now, 0, policy);
    assert_eq!(
        plan_retry(&profile, RetryInput {
            generation: STALE_GENERATION,
            ..fixed
        }),
        Err(DeadlineLeaseError::StaleGeneration {
            expected: ACTIVE_GENERATION,
            actual: STALE_GENERATION,
        })
    );
    assert_eq!(
        plan_retry(&profile, RetryInput {
            entropy_jitter_ticks: Some(0),
            ..fixed
        }),
        Err(DeadlineLeaseError::JitterOutOfBounds { actual: 0, maximum: 0 })
    );
    let jitter_policy = RetryPolicy {
        jitter: RetryJitter::Bounded {
            maximum_ticks: RETRY_JITTER,
        },
        ..policy
    };
    let jittered = RetryInput {
        policy: jitter_policy,
        ..fixed
    };
    assert_eq!(plan_retry(&profile, jittered), Err(DeadlineLeaseError::JitterRequired));
    assert_eq!(
        plan_retry(&profile, RetryInput {
            entropy_jitter_ticks: Some(RETRY_JITTER + 1),
            ..jittered
        }),
        Err(DeadlineLeaseError::JitterOutOfBounds {
            actual: RETRY_JITTER + 1,
            maximum: RETRY_JITTER
        })
    );
    let far = virtual_time(u64::MAX);
    assert_eq!(
        plan_retry(&profile, RetryInput { now: &far, ..fixed }),
        Err(DeadlineLeaseError::Arithmetic(TimeArithmeticError::Overflow))
    );
    let mut wrong_profile = profile.clone();
    wrong_profile.supported_domains = vec![TimeDomain::Logical];
    assert_eq!(
        plan_retry(&wrong_profile, fixed),
        Err(DeadlineLeaseError::Arithmetic(TimeArithmeticError::UnsupportedDomain(TimeDomain::Virtual)))
    );
    assert_eq!(now, virtual_time(DEADLINE_TICKS));
}

fn exponential_retry_policy() -> RetryPolicy {
    RetryPolicy {
        maximum_attempts: u64::MAX,
        base_backoff_ticks: AUDIT_RETRY_BASE,
        maximum_backoff_ticks: PROFILE_LIMIT,
        backoff: RetryBackoff::Exponential,
        jitter: RetryJitter::None,
    }
}

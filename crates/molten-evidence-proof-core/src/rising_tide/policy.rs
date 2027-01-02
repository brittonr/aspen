//! Canonical `#![no_std]` Kamacite `RisingTidePolicy` bitmask and provenance-class parity bridge.
//!
//! Consumes `kamacite_core::fleet_domain_types::RisingTidePolicy` and
//! `kamacite_core::fleet_domain_types::RisingTideProvenanceClass` directly without hand-forking
//! policy bitmasks.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

pub use kamacite_core::fleet_domain_types::RisingTidePolicy;

pub type KamaciteRisingTideProvenanceClass = kamacite_core::fleet_domain_types::RisingTideProvenanceClass;

pub const KAMACITE_FLEET_DOMAIN_SCHEMA_BLAKE3: &str = kamacite_core::fleet_domain_types::SCHEMA_BLAKE3;

/// Mandatory fail-closed guard bits in [`RisingTidePolicy`]: class substitution must be denied,
/// cryptographic signatures must be required, and stale generation fences must fail closed.
pub const REQUIRED_RISING_TIDE_GUARD_BITS: u32 = RisingTidePolicy::DENY_CLASS_SUBSTITUTION
    | RisingTidePolicy::REQUIRE_SIGNED_RECEIPTS
    | RisingTidePolicy::FAIL_CLOSED_ON_STALE_FENCE;

const _: () = assert!(RisingTidePolicy::is_valid_bits(REQUIRED_RISING_TIDE_GUARD_BITS));

impl From<crate::rising_tide::RisingTideProvenanceClass> for KamaciteRisingTideProvenanceClass {
    fn from(class: crate::rising_tide::RisingTideProvenanceClass) -> Self {
        match class {
            crate::rising_tide::RisingTideProvenanceClass::LoopbackUnit => Self::LoopbackUnit,
            crate::rising_tide::RisingTideProvenanceClass::CassetteReplay => Self::CassetteReplay,
            crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm => {
                Self::DeterministicChaosControlVm
            }
            crate::rising_tide::RisingTideProvenanceClass::FreshPhysicalHost => Self::FreshPhysicalHost,
            crate::rising_tide::RisingTideProvenanceClass::CrossHostLive => Self::CrossHostLive,
        }
    }
}

impl From<KamaciteRisingTideProvenanceClass> for crate::rising_tide::RisingTideProvenanceClass {
    fn from(class: KamaciteRisingTideProvenanceClass) -> Self {
        match class {
            KamaciteRisingTideProvenanceClass::LoopbackUnit => Self::LoopbackUnit,
            KamaciteRisingTideProvenanceClass::CassetteReplay => Self::CassetteReplay,
            KamaciteRisingTideProvenanceClass::DeterministicChaosControlVm => Self::DeterministicChaosControlVm,
            KamaciteRisingTideProvenanceClass::FreshPhysicalHost => Self::FreshPhysicalHost,
            KamaciteRisingTideProvenanceClass::CrossHostLive => Self::CrossHostLive,
        }
    }
}

/// Returns `true` when `policy` enables all mandatory Rising-Tide fail-closed guard bits.
#[must_use]
pub const fn rising_tide_policy_enforces_fail_closed_guards(policy: RisingTidePolicy) -> bool {
    policy.contains(REQUIRED_RISING_TIDE_GUARD_BITS)
}

/// Maps a single [`crate::rising_tide::RisingTideProvenanceClass`] to its bit in
/// [`RisingTidePolicy`].
#[must_use]
pub const fn rising_tide_provenance_policy_bit(class: crate::rising_tide::RisingTideProvenanceClass) -> u32 {
    match class {
        crate::rising_tide::RisingTideProvenanceClass::LoopbackUnit => RisingTidePolicy::REQUIRE_LOOPBACK_UNIT,
        crate::rising_tide::RisingTideProvenanceClass::CassetteReplay => RisingTidePolicy::REQUIRE_CASSETTE_REPLAY,
        crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm => {
            RisingTidePolicy::REQUIRE_CHAOS_CONTROL_VM
        }
        crate::rising_tide::RisingTideProvenanceClass::FreshPhysicalHost => {
            RisingTidePolicy::REQUIRE_FRESH_PHYSICAL_HOST
        }
        crate::rising_tide::RisingTideProvenanceClass::CrossHostLive => RisingTidePolicy::REQUIRE_CROSS_HOST_LIVE,
    }
}

/// Projects the provenance-class requirement bits of a Kamacite [`RisingTidePolicy`] into an
/// ordered slice of Aspen [`crate::rising_tide::RisingTideProvenanceClass`] values.
#[must_use]
pub fn rising_tide_policy_required_classes(
    policy: RisingTidePolicy,
) -> alloc::vec::Vec<crate::rising_tide::RisingTideProvenanceClass> {
    let mut classes = alloc::vec::Vec::with_capacity(crate::rising_tide::RisingTideProvenanceClass::ALL.len());
    for class in crate::rising_tide::RisingTideProvenanceClass::ALL {
        if policy.contains(rising_tide_provenance_policy_bit(class)) {
            classes.push(class);
        }
    }
    classes
}

/// Builds a strict fail-closed [`RisingTidePolicy`] requiring `classes` plus all mandatory
/// anti-substitution, signature, and stale-fence guard bits.
#[must_use]
pub fn rising_tide_policy_from_required_classes(
    classes: &[crate::rising_tide::RisingTideProvenanceClass],
) -> RisingTidePolicy {
    let mut bits = REQUIRED_RISING_TIDE_GUARD_BITS;
    for &class in classes {
        bits |= rising_tide_provenance_policy_bit(class);
    }
    match RisingTidePolicy::from_bits(bits) {
        Ok(policy) => policy,
        Err(_) => RisingTidePolicy::empty(),
    }
}

/// Evaluates world promotion strictly under a Kamacite [`RisingTidePolicy`] bitmask.
///
/// Fails closed if any mandatory guard bit (`DENY_CLASS_SUBSTITUTION`,
/// `REQUIRE_SIGNED_RECEIPTS`, `FAIL_CLOSED_ON_STALE_FENCE`) is unset, or if no provenance class
/// requirement bit is enabled.
#[must_use]
pub fn evaluate_world_promotion_with_policy(
    policy: RisingTidePolicy,
    input: crate::rising_tide::PromotionEvalInput<'_>,
) -> crate::rising_tide::RisingTidePromotionVerdict {
    let required_classes = rising_tide_policy_required_classes(policy);
    if !rising_tide_policy_enforces_fail_closed_guards(policy) {
        return crate::rising_tide::RisingTidePromotionVerdict {
            schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
            allowed: false,
            decision: crate::rising_tide::PromotionDecision::Deny,
            candidate_generation_blake3: alloc::string::String::from(input.candidate_gen),
            evaluated_at_unix_secs: input.now_unix_secs,
            required_classes: required_classes.clone(),
            satisfied_classes: alloc::collections::BTreeMap::new(),
            missing_classes: required_classes,
            uncovered_repos: input.expected_repo_revs.keys().cloned().collect(),
            rejected_receipts: alloc::vec::Vec::new(),
            reasons: alloc::vec![alloc::string::String::from(
                "RisingTidePolicy missing mandatory fail-closed guard bits (DENY_CLASS_SUBSTITUTION | REQUIRE_SIGNED_RECEIPTS | FAIL_CLOSED_ON_STALE_FENCE)",
            )],
            break_glass_used: false,
            break_glass_approver_kind: None,
            break_glass_non_claims: alloc::vec::Vec::new(),
        };
    }
    debug_assert!(rising_tide_policy_enforces_fail_closed_guards(policy));
    debug_assert!(required_classes.len() <= crate::rising_tide::RisingTideProvenanceClass::ALL.len());
    let policy_input = crate::rising_tide::PromotionEvalInput {
        required_classes: &required_classes,
        ..input
    };
    crate::rising_tide::evaluate_world_promotion(policy_input)
}

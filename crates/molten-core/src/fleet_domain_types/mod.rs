//! Canonical `#![no_std]` Kamacite `vein`-generated fleet domain types and schema-pin helpers.
//!
//! All structs, bitmasks, closed enums, and `SCHEMA_BLAKE3` originate directly from
//! `kamacite_core::fleet_domain_types` with zero hand-forked shadow definitions.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

pub use kamacite_core::fleet_domain_types::B3Digest;
pub use kamacite_core::fleet_domain_types::Blake3Hex;
pub use kamacite_core::fleet_domain_types::DomainTypeError;
pub use kamacite_core::fleet_domain_types::FlakeReplayRecord;
pub use kamacite_core::fleet_domain_types::FleetTcbPins;
pub use kamacite_core::fleet_domain_types::MantleGcLease;
pub use kamacite_core::fleet_domain_types::MantleRemoteBuilders;
pub use kamacite_core::fleet_domain_types::MantleSealPolicy;
pub use kamacite_core::fleet_domain_types::QuorumAuthPolicy;
pub use kamacite_core::fleet_domain_types::QuorumThreshold;
pub use kamacite_core::fleet_domain_types::RescueGuardPolicy;
pub use kamacite_core::fleet_domain_types::RisingTidePolicy;
pub use kamacite_core::fleet_domain_types::RisingTideProvenanceClass;
pub use kamacite_core::fleet_domain_types::SCHEMA_BLAKE3;
pub use kamacite_core::fleet_domain_types::SourceGateTrust;
pub use kamacite_core::fleet_domain_types::SymlinkClass;

#[cfg(test)]
mod tests;

/// Pinned lowercase 64-hex BLAKE3 digest of the canonical Kamacite fleet domain schema.
pub const PINNED_FLEET_DOMAIN_SCHEMA_BLAKE3: &str = "24e83fdb1d4b3f38fa9e8c00b051d57536eec2c3e080a3e5ce77b5c6eb0b7527";

const _: () = assert!(SCHEMA_BLAKE3.len() == 64);
const _: () = assert!(PINNED_FLEET_DOMAIN_SCHEMA_BLAKE3.len() == 64);
const _: () = assert!(QuorumAuthPolicy::is_valid_bits(QuorumAuthPolicy::DEFINED_MASK));
const _: () = assert!(RisingTidePolicy::is_valid_bits(RisingTidePolicy::DEFINED_MASK));
const _: () = assert!(MantleSealPolicy::is_valid_bits(MantleSealPolicy::DEFINED_MASK));
const _: () = assert!(RescueGuardPolicy::is_valid_bits(RescueGuardPolicy::DEFINED_MASK));

/// Constant-time-shaped `const` byte comparison of a candidate schema digest against
/// `kamacite_core::fleet_domain_types::SCHEMA_BLAKE3`.
#[must_use]
pub const fn matches_kamacite_schema_blake3(candidate: &str) -> bool {
    let lhs = candidate.as_bytes();
    let rhs = SCHEMA_BLAKE3.as_bytes();
    if lhs.len() != rhs.len() {
        return false;
    }
    let mut index = 0usize;
    let mut diff = 0u8;
    while index < lhs.len() {
        diff |= lhs[index] ^ rhs[index];
        index = index.saturating_add(1);
    }
    diff == 0
}

/// Verifies that an operator- or contract-pinned schema digest matches the compiled Kamacite
/// `SCHEMA_BLAKE3` constant.
pub fn verify_fleet_domain_schema_blake3(expected: &str) -> Result<(), DomainTypeError> {
    if matches_kamacite_schema_blake3(expected) {
        Ok(())
    } else {
        Err(DomainTypeError {
            type_name: "SCHEMA_BLAKE3",
            pattern: SCHEMA_BLAKE3,
        })
    }
}

/// Strict fail-closed `QuorumAuthPolicy` with all defined bits set.
#[must_use]
pub const fn strict_quorum_auth_policy() -> QuorumAuthPolicy {
    match QuorumAuthPolicy::from_bits(QuorumAuthPolicy::DEFINED_MASK) {
        Ok(policy) => policy,
        Err(_) => QuorumAuthPolicy::empty(),
    }
}

/// Strict fail-closed `RisingTidePolicy` with all defined bits set.
#[must_use]
pub const fn strict_rising_tide_policy() -> RisingTidePolicy {
    match RisingTidePolicy::from_bits(RisingTidePolicy::DEFINED_MASK) {
        Ok(policy) => policy,
        Err(_) => RisingTidePolicy::empty(),
    }
}

/// Strict fail-closed `MantleSealPolicy` with all defined bits set.
#[must_use]
pub const fn strict_mantle_seal_policy() -> MantleSealPolicy {
    match MantleSealPolicy::from_bits(MantleSealPolicy::DEFINED_MASK) {
        Ok(policy) => policy,
        Err(_) => MantleSealPolicy::empty(),
    }
}

/// Strict fail-closed `RescueGuardPolicy` with all defined bits set.
#[must_use]
pub const fn strict_rescue_guard_policy() -> RescueGuardPolicy {
    match RescueGuardPolicy::from_bits(RescueGuardPolicy::DEFINED_MASK) {
        Ok(policy) => policy,
        Err(_) => RescueGuardPolicy::empty(),
    }
}

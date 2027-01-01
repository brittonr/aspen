//! Canonical `#![no_std]` Kamacite `vein`-generated fleet policy types and `source-gate-trust` /
//! zero-trust quorum parity helpers.
//!
//! All policy bitmasks (`QuorumAuthPolicy`, `RescueGuardPolicy`, `MantleSealPolicy`), bounded
//! counts (`QuorumThreshold`), and records (`SourceGateTrust`, `FleetTcbPins`) originate directly
//! from `kamacite_core::fleet_domain_types` with zero hand-forked shadow structs.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

pub use kamacite_core::fleet_domain_types::Blake3Hex;
pub use kamacite_core::fleet_domain_types::DomainTypeError;
pub use kamacite_core::fleet_domain_types::FleetTcbPins;
pub use kamacite_core::fleet_domain_types::MantleSealPolicy;
pub use kamacite_core::fleet_domain_types::QuorumAuthPolicy;
pub use kamacite_core::fleet_domain_types::QuorumThreshold;
pub use kamacite_core::fleet_domain_types::RescueGuardPolicy;
pub use kamacite_core::fleet_domain_types::SCHEMA_BLAKE3;
pub use kamacite_core::fleet_domain_types::SourceGateTrust;
pub use kamacite_core::fleet_domain_types::SymlinkClass;

#[cfg(test)]
mod tests;

/// Mandatory fail-closed `QuorumAuthPolicy` bitmask flags required for zero-trust threshold
/// authority enforcement.
pub const REQUIRED_ZERO_TRUST_QUORUM_BITS: u32 = QuorumAuthPolicy::REQUIRE_THRESHOLD_QUORUM
    | QuorumAuthPolicy::REQUIRE_DISTINCT_CUSTODY_DOMAINS
    | QuorumAuthPolicy::DENY_SELF_APPROVAL
    | QuorumAuthPolicy::REQUIRE_EPHEMERAL_TTL_BOUND
    | QuorumAuthPolicy::REQUIRE_AUDIT_RECEIPT;

/// Mandatory fail-closed `RescueGuardPolicy` bitmask flags required for TCB rescue protection.
pub const REQUIRED_STRICT_RESCUE_BITS: u64 = RescueGuardPolicy::PROTECTED_RESCUE_ALLOWLIST
    | RescueGuardPolicy::DENY_SYMLINK_TRAVERSAL
    | RescueGuardPolicy::REQUIRE_READONLY_BOOT
    | RescueGuardPolicy::DENY_NETWORK_RECOVERY
    | RescueGuardPolicy::REQUIRE_SIGNED_IMAGE
    | RescueGuardPolicy::AUDIT_ALL_OPERATIONS;

/// Mandatory fail-closed `MantleSealPolicy` bitmask flags required for sealed TCB builds.
pub const REQUIRED_STRICT_SEAL_BITS: u32 = MantleSealPolicy::REQUIRE_BLAKE3_DIGEST
    | MantleSealPolicy::DENY_FLOATING_INPUTS
    | MantleSealPolicy::REQUIRE_SANDBOX_ISOLATION
    | MantleSealPolicy::DENY_NETWORK_DURING_BUILD
    | MantleSealPolicy::REQUIRE_SIGNATURE_VERIFY
    | MantleSealPolicy::REJECT_DANGLING_SYMLINKS;

const _: () = assert!(QuorumAuthPolicy::is_valid_bits(REQUIRED_ZERO_TRUST_QUORUM_BITS));
const _: () = assert!(RescueGuardPolicy::is_valid_bits(REQUIRED_STRICT_RESCUE_BITS));
const _: () = assert!(MantleSealPolicy::is_valid_bits(REQUIRED_STRICT_SEAL_BITS));

/// Returns `true` when `policy` enables all mandatory zero-trust quorum invariants.
#[must_use]
pub const fn quorum_auth_policy_enforces_zero_trust(policy: QuorumAuthPolicy) -> bool {
    policy.contains(REQUIRED_ZERO_TRUST_QUORUM_BITS)
}

/// Returns `true` when `policy` explicitly permits offline local break-glass recovery.
#[must_use]
pub const fn quorum_auth_policy_allows_offline_breakglass(policy: QuorumAuthPolicy) -> bool {
    policy.contains(QuorumAuthPolicy::ALLOW_OFFLINE_BREAKGLASS_LOCAL)
}

/// Validates that a Kamacite `QuorumAuthPolicy` enforces zero-trust invariants and that
/// `total_approvers` can satisfy `threshold`.
pub fn validate_quorum_policy_and_threshold(
    policy: QuorumAuthPolicy,
    threshold: QuorumThreshold,
    total_approvers: u8,
) -> Result<(), DomainTypeError> {
    if !quorum_auth_policy_enforces_zero_trust(policy) {
        return Err(DomainTypeError {
            type_name: "QuorumAuthPolicy",
            pattern: "required_zero_trust_bits",
        });
    }
    if total_approvers < threshold.get() {
        return Err(DomainTypeError {
            type_name: "QuorumThreshold",
            pattern: "threshold<=total_approvers",
        });
    }
    Ok(())
}

/// Encodes a 32-byte Ed25519 verifying key into canonical lowercase 64-hex text.
#[must_use]
pub fn encode_pubkey_hex(bytes: &[u8; 32]) -> alloc::string::String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = alloc::string::String::with_capacity(64);
    for &byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

/// Projects `noble_admit_core::SourceGateTrustClaims` onto the canonical Kamacite
/// `SourceGateTrust` domain record bound to a validated `QuorumAuthPolicy`.
pub fn source_gate_trust_from_claims(
    claims: &crate::noble_admit_core::SourceGateTrustClaims,
    quorum_auth_policy: QuorumAuthPolicy,
    non_claims: alloc::vec::Vec<alloc::string::String>,
) -> Result<SourceGateTrust, DomainTypeError> {
    let molten_bin_blake3 = Blake3Hex::try_from(claims.molten_bin_blake3.as_hex())?;
    let fleet_tcb_pins_blake3 = Blake3Hex::try_from(claims.fleet_tcb_pins_blake3.as_hex())?;
    let claimed_signer_pubkey_hex = Blake3Hex::try_from(encode_pubkey_hex(&claims.claimed_signer_pubkey))?;
    Ok(SourceGateTrust {
        schema: alloc::string::String::from(SourceGateTrust::SCHEMA_VERSION),
        host: claims.host.clone(),
        molten_bin_path: claims.molten_bin_path.clone(),
        molten_bin_blake3,
        fleet_tcb_ca_dir: claims.fleet_tcb_ca_dir.clone(),
        fleet_tcb_pins_blake3,
        claimed_signer_pubkey_hex,
        quorum_auth_policy,
        non_claims,
    })
}

/// Verifies field-for-field canonical parity between a Kamacite `SourceGateTrust` record and
/// `noble_admit_core::SourceGateTrustClaims`.
#[must_use]
pub fn source_gate_trust_matches_claims(
    record: &SourceGateTrust,
    claims: &crate::noble_admit_core::SourceGateTrustClaims,
) -> bool {
    record.schema == SourceGateTrust::SCHEMA_VERSION
        && record.schema == crate::noble_admit_core::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA
        && record.host == claims.host
        && record.molten_bin_path == claims.molten_bin_path
        && record.molten_bin_blake3.as_str() == claims.molten_bin_blake3.as_hex()
        && record.fleet_tcb_ca_dir == claims.fleet_tcb_ca_dir
        && record.fleet_tcb_pins_blake3.as_str() == claims.fleet_tcb_pins_blake3.as_hex()
        && record.claimed_signer_pubkey_hex.as_str() == encode_pubkey_hex(&claims.claimed_signer_pubkey)
}

/// Validates a canonical Kamacite `FleetTcbPins` record against strict fail-closed rescue and
/// Mantle seal policy invariants.
pub fn validate_fleet_tcb_pins(pins: &FleetTcbPins) -> Result<(), DomainTypeError> {
    if pins.schema != FleetTcbPins::SCHEMA_VERSION {
        return Err(DomainTypeError {
            type_name: "FleetTcbPins",
            pattern: FleetTcbPins::SCHEMA_VERSION,
        });
    }
    if !pins.rescue_guard_policy.contains(REQUIRED_STRICT_RESCUE_BITS) {
        return Err(DomainTypeError {
            type_name: "RescueGuardPolicy",
            pattern: "required_strict_rescue_bits",
        });
    }
    if !pins.mantle_seal_policy.contains(REQUIRED_STRICT_SEAL_BITS) {
        return Err(DomainTypeError {
            type_name: "MantleSealPolicy",
            pattern: "required_strict_seal_bits",
        });
    }
    Ok(())
}

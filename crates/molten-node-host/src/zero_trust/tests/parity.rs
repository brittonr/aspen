//! Cross-core parity guard for `PROTECTED_RESCUE_ALLOWLIST` and Zero-Trust timing constants.

use super::super::*;

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn protected_rescue_allowlist_and_zero_trust_constants_match_across_pure_cores() {
    let auth_allowlist = molten_capability_authority_core::zero_trust::PROTECTED_RESCUE_ALLOWLIST;
    let fsm_allowlist = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST;
    assert_eq!(auth_allowlist.len(), 7);
    assert_eq!(fsm_allowlist.len(), 7);
    for (auth_entry, fsm_entry) in auth_allowlist.iter().zip(fsm_allowlist.iter()) {
        assert_eq!(auth_entry.rescue_id, fsm_entry.rescue_id);
        assert_eq!(auth_entry.cgroup_prefix, fsm_entry.cgroup_prefix);
        assert_eq!(auth_entry.required_store_prefix, fsm_entry.required_store_prefix);
        assert_eq!(auth_entry.required_store_binary_suffix, fsm_entry.required_store_binary_suffix);
        match (auth_entry.unit_match, fsm_entry.unit_match) {
            (
                molten_capability_authority_core::zero_trust::ProtectedRescueUnitMatch::Exact(a),
                molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Exact(b),
            ) => assert_eq!(a, b),
            (
                molten_capability_authority_core::zero_trust::ProtectedRescueUnitMatch::Prefix(a),
                molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Prefix(b),
            ) => assert_eq!(a, b),
            other => panic!("unit_match drift for {}: {other:?}", auth_entry.rescue_id),
        }
    }
    assert_eq!(
        molten_capability_authority_core::zero_trust::MAX_CONTAINMENT_REVOCATION_SLO_MS,
        MAX_CONTAINMENT_REVOCATION_SLO_MS
    );
    assert_eq!(molten_capability_authority_core::zero_trust::MAX_CONTAINMENT_REVOCATION_SLO_MS, 100);
    assert_eq!(
        molten_capability_authority_core::zero_trust::MAX_EPHEMERAL_LEASE_TTL_SECS,
        molten_vault_core::BREAK_GLASS_MAX_RECOVERY_TTL_SECS
    );
    assert_eq!(molten_capability_authority_core::zero_trust::MAX_EPHEMERAL_LEASE_TTL_SECS, 900);
}

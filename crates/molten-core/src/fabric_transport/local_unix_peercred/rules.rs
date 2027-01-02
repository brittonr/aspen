//! Pure `#![no_std]` validation and admission laws for `molten.fabric.local-unix-peercred.v1`.

use alloc::string::ToString;

use super::*;

/// Validate whether a local listener binding is permitted under `mode`.
///
/// In [`LocalTransportEnforcementMode::Enforce`], unauthenticated loopback HTTP listeners
/// (`127.0.0.1` / `::1`) MUST NOT bind and deny fail-closed.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub const fn validate_local_listener_binding(
    binding_kind: LocalListenerBindingKind,
    mode: LocalTransportEnforcementMode,
) -> Result<(), LocalPeerCredIssue> {
    match (binding_kind, mode) {
        (LocalListenerBindingKind::AfUnixPeerCred, LocalTransportEnforcementMode::Audit)
        | (LocalListenerBindingKind::AfUnixPeerCred, LocalTransportEnforcementMode::Enforce)
        | (LocalListenerBindingKind::LoopbackHttpLegacy, LocalTransportEnforcementMode::Audit) => Ok(()),
        (LocalListenerBindingKind::LoopbackHttpLegacy, LocalTransportEnforcementMode::Enforce) => {
            Err(LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
        }
    }
}

/// Validate structural invariants on a [`LocalPeerCredentialObservation`].
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn validate_local_peer_observation(observation: &LocalPeerCredentialObservation) -> Result<(), LocalPeerCredIssue> {
    if observation.schema != LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA {
        return Err(LocalPeerCredIssue::InvalidObservationSchema);
    }
    if observation.pid == 0 {
        return Err(LocalPeerCredIssue::InvalidObservationPid);
    }
    if observation.socket_generation == 0 {
        return Err(LocalPeerCredIssue::InvalidSocketGeneration);
    }
    if !is_valid_cgroup_class_ref(&observation.cgroup_class_ref) {
        return Err(LocalPeerCredIssue::InvalidCgroupClass);
    }
    if !is_valid_unit_ref(&observation.systemd_unit_ref) {
        return Err(LocalPeerCredIssue::InvalidSystemdUnit);
    }
    if observation.auth_mechanism == LocalPeerAuthMechanism::SoPeerCredOnly && observation.is_pidfd_verified {
        return Err(LocalPeerCredIssue::MissingPidfdVerification);
    }
    debug_assert!(observation.pid > 0 && observation.socket_generation > 0);
    debug_assert_eq!(observation.schema, LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA);
    Ok(())
}

/// Validate structural invariants on a [`LocalPeerAdmissionPolicy`].
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn validate_local_peer_policy(policy: &LocalPeerAdmissionPolicy) -> Result<(), LocalPeerCredIssue> {
    if policy.profile_id != LOCAL_UNIX_PEERCRED_PROFILE {
        return Err(LocalPeerCredIssue::InvalidProfile);
    }
    if policy.expected_socket_generation == 0
        || policy.allowed_uids.is_empty()
        || (policy.allowed_uids.len() as u64) > MAX_LOCAL_PEER_POLICY_ENTRIES
    {
        return Err(LocalPeerCredIssue::InvalidPolicyBounds);
    }
    if policy.allowed_cgroup_prefixes.is_empty()
        || (policy.allowed_cgroup_prefixes.len() as u64) > MAX_LOCAL_PEER_POLICY_ENTRIES
    {
        return Err(LocalPeerCredIssue::InvalidPolicyBounds);
    }
    if policy.allowed_units.is_empty() || (policy.allowed_units.len() as u64) > MAX_LOCAL_PEER_POLICY_ENTRIES {
        return Err(LocalPeerCredIssue::InvalidPolicyBounds);
    }
    if policy.allowed_cgroup_prefixes.iter().any(|prefix| !is_valid_cgroup_class_ref(prefix)) {
        return Err(LocalPeerCredIssue::InvalidCgroupClass);
    }
    if policy.allowed_units.iter().any(|unit| !is_valid_unit_ref(unit)) {
        return Err(LocalPeerCredIssue::InvalidSystemdUnit);
    }
    debug_assert_eq!(policy.profile_id, LOCAL_UNIX_PEERCRED_PROFILE);
    debug_assert!(!policy.allowed_uids.is_empty() && !policy.allowed_units.is_empty());
    Ok(())
}

/// Pure `#![no_std]` admission check binding kernel-verified `SO_PEERCRED`/`SO_PEERPIDFD`
/// provenance to an explicit scoped capability proofset.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn admit_local_unix_peer(
    policy: &LocalPeerAdmissionPolicy,
    observation: &LocalPeerCredentialObservation,
    capability: &LocalPeerCapabilityBinding,
) -> Result<LocalPeerAdmissionReceipt, LocalPeerCredIssue> {
    validate_local_peer_policy(policy)?;
    validate_local_peer_observation(observation)?;
    check_provenance_against_policy(policy, observation)?;
    check_capability_binding(observation, capability)?;

    let receipt_ref = compute_local_peer_receipt_ref(policy, observation, capability);
    debug_assert!(crate::shared::is_canonical_blake3_ref(&receipt_ref));
    debug_assert_eq!(observation.socket_generation, policy.expected_socket_generation);
    Ok(LocalPeerAdmissionReceipt {
        schema: LOCAL_UNIX_PEERCRED_RECEIPT_SCHEMA.to_string(),
        profile_id: policy.profile_id.clone(),
        verified_uid: observation.uid,
        verified_gid: observation.gid,
        cgroup_class_ref: observation.cgroup_class_ref.clone(),
        systemd_unit_ref: observation.systemd_unit_ref.clone(),
        socket_generation: observation.socket_generation,
        auth_mechanism: observation.auth_mechanism,
        requested_port: capability.requested_port.clone(),
        capability_proof_ref: capability.capability_proof_ref.clone(),
        receipt_ref,
    })
}

fn check_provenance_against_policy(
    policy: &LocalPeerAdmissionPolicy,
    observation: &LocalPeerCredentialObservation,
) -> Result<(), LocalPeerCredIssue> {
    if policy.requires_pidfd_verification
        && (observation.auth_mechanism != LocalPeerAuthMechanism::SoPeerCredAndPidfd || !observation.is_pidfd_verified)
    {
        return Err(LocalPeerCredIssue::MissingPidfdVerification);
    }
    if observation.socket_generation != policy.expected_socket_generation {
        return Err(LocalPeerCredIssue::StaleSocketGeneration);
    }
    if !policy.allowed_uids.contains(&observation.uid) {
        return Err(LocalPeerCredIssue::UidNotAdmitted);
    }
    if !policy.allowed_cgroup_prefixes.iter().any(|prefix| {
        cgroup_matches_prefix(CgroupMatch {
            cgroup_class_ref: &observation.cgroup_class_ref,
            allowed_prefix: prefix,
        })
    }) {
        return Err(LocalPeerCredIssue::CgroupNotAdmitted);
    }
    if !policy.allowed_units.iter().any(|unit| unit == &observation.systemd_unit_ref) {
        return Err(LocalPeerCredIssue::UnitNotAdmitted);
    }
    debug_assert_eq!(observation.socket_generation, policy.expected_socket_generation);
    debug_assert!(policy.allowed_uids.contains(&observation.uid));
    Ok(())
}

fn check_capability_binding(
    observation: &LocalPeerCredentialObservation,
    capability: &LocalPeerCapabilityBinding,
) -> Result<(), LocalPeerCredIssue> {
    if !crate::shared::is_canonical_blake3_ref(&capability.capability_proof_ref) {
        return Err(LocalPeerCredIssue::MissingCapabilityProof);
    }
    if !is_valid_port_identifier(&capability.requested_port) {
        return Err(LocalPeerCredIssue::InvalidRequestedPort);
    }
    if capability.holder_uid != observation.uid {
        return Err(LocalPeerCredIssue::CapabilityHolderUidMismatch);
    }
    if capability.holder_unit_ref != observation.systemd_unit_ref {
        return Err(LocalPeerCredIssue::CapabilityHolderUnitMismatch);
    }
    Ok(())
}

struct CgroupMatch<'a> {
    cgroup_class_ref: &'a str,
    allowed_prefix: &'a str,
}

fn cgroup_matches_prefix(check: CgroupMatch<'_>) -> bool {
    if check.cgroup_class_ref == check.allowed_prefix {
        return true;
    }
    let Some(rest) = check.cgroup_class_ref.strip_prefix(check.allowed_prefix) else {
        return false;
    };
    rest.starts_with('/')
}

fn is_valid_cgroup_class_ref(value: &str) -> bool {
    !value.is_empty()
        && (value.len() as u64) <= MAX_LOCAL_PEER_TEXT_BYTES
        && !value.starts_with('/')
        && !value.ends_with('/')
        && !value.contains("..")
        && !value.contains("//")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'@' | b'\\'))
}

fn is_valid_unit_ref(value: &str) -> bool {
    !value.is_empty()
        && (value.len() as u64) <= MAX_LOCAL_PEER_TEXT_BYTES
        && !value.contains('/')
        && !value.contains("..")
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'@'))
}

fn is_valid_port_identifier(value: &str) -> bool {
    !value.is_empty()
        && (value.len() as u64) <= MAX_LOCAL_PEER_TEXT_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/'))
}

fn compute_local_peer_receipt_ref(
    policy: &LocalPeerAdmissionPolicy,
    observation: &LocalPeerCredentialObservation,
    capability: &LocalPeerCapabilityBinding,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LOCAL_PEER_RECEIPT_DOMAIN);
    hash_len_prefixed(&mut hasher, policy.profile_id.as_bytes());
    hasher.update(&observation.uid.to_le_bytes());
    hasher.update(&observation.gid.to_le_bytes());
    hasher.update(&observation.socket_generation.to_le_bytes());
    hash_len_prefixed(&mut hasher, observation.cgroup_class_ref.as_bytes());
    hash_len_prefixed(&mut hasher, observation.systemd_unit_ref.as_bytes());
    hash_len_prefixed(&mut hasher, observation.auth_mechanism.as_str().as_bytes());
    hash_len_prefixed(&mut hasher, capability.requested_port.as_bytes());
    hash_len_prefixed(&mut hasher, capability.capability_proof_ref.as_bytes());
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

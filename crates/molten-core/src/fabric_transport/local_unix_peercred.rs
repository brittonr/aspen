//! Pure `#![no_std]` kernel-authenticated local `AF_UNIX` (`SO_PEERCRED` / `SO_PEERPIDFD`)
//! transport profile descriptors, observation validation, and admission laws.
//!
//! Zero `std::os::unix`, zero raw file descriptors, zero sockets, zero filesystem I/O, and zero
//! ambient clocks. Consistent with Aspen's identity-separation contract, kernel peer credentials
//! authenticate local transport provenance and block SSRF, DNS-rebinding, and cross-UID
//! impersonation, but NEVER substitute for explicit scoped capability authorization.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Canonical local authenticated `AF_UNIX` transport profile identifier.
pub const LOCAL_UNIX_PEERCRED_PROFILE: &str = "molten.fabric.local-unix-peercred.v1";
/// Canonical schema tag for [`LocalPeerCredentialObservation`].
pub const LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA: &str = "molten.fabric.local-unix-peercred-observation.v1";
/// Canonical schema tag for redacted [`LocalPeerAdmissionReceipt`] records.
pub const LOCAL_UNIX_PEERCRED_RECEIPT_SCHEMA: &str = "molten.fabric.local-unix-peercred-receipt.v1";
/// Maximum byte length of canonical text fields in local peer observations and policies.
pub const MAX_LOCAL_PEER_TEXT_BYTES: u64 = 256;
/// Maximum number of admitted UIDs, cgroup prefixes, or systemd units in one policy.
pub const MAX_LOCAL_PEER_POLICY_ENTRIES: u64 = 256;

const LOCAL_PEER_RECEIPT_DOMAIN: &[u8] = b"molten.fabric.local-unix-peercred-receipt.v1\0";

/// Kernel peer authentication mechanism observed at `accept()` time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalPeerAuthMechanism {
    SoPeerCredOnly,
    SoPeerCredAndPidfd,
}

impl LocalPeerAuthMechanism {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SoPeerCredOnly => "so-peercred-only",
            Self::SoPeerCredAndPidfd => "so-peercred-and-pidfd",
        }
    }
}

/// Enforcement phase for local Aspen fabric transport binding and peer admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalTransportEnforcementMode {
    Audit,
    Enforce,
}

impl LocalTransportEnforcementMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Audit => "audit",
            Self::Enforce => "enforce",
        }
    }
}

/// Local listener binding class evaluated against [`LocalTransportEnforcementMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalListenerBindingKind {
    AfUnixPeerCred,
    LoopbackHttpLegacy,
}

impl LocalListenerBindingKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AfUnixPeerCred => "af-unix-peercred",
            Self::LoopbackHttpLegacy => "loopback-http-legacy",
        }
    }
}

/// Immutable, redacted in-memory peer credential observation projected from Linux `SO_PEERCRED`
/// and race-free `SO_PEERPIDFD` at `accept()` time.
///
/// Never carries raw file descriptors (`pidfd`) or ambient host filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerCredentialObservation {
    pub schema: String,
    pub uid: u32,
    pub gid: u32,
    pub pid: u32,
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub socket_generation: u64,
    pub auth_mechanism: LocalPeerAuthMechanism,
    pub is_pidfd_verified: bool,
}

/// Pure admission policy for local `AF_UNIX` peer provenance verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAdmissionPolicy {
    pub profile_id: String,
    pub allowed_uids: Vec<u32>,
    pub allowed_cgroup_prefixes: Vec<String>,
    pub allowed_units: Vec<String>,
    pub expected_socket_generation: u64,
    pub requires_pidfd_verification: bool,
    pub enforcement_mode: LocalTransportEnforcementMode,
}

/// Scoped capability binding paired with a local `AF_UNIX` connection.
///
/// Enforces Aspen's identity-separation law: OS peer credentials alone never grant ambient
/// authority; a canonical scoped capability proofset bound to the verified holder is mandatory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerCapabilityBinding {
    pub capability_proof_ref: String,
    pub holder_uid: u32,
    pub holder_unit_ref: String,
    pub requested_port: String,
}

/// Typed fail-closed denial reasons for `molten.fabric.local-unix-peercred.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalPeerCredIssue {
    InvalidProfile,
    InvalidPolicyBounds,
    InvalidObservationSchema,
    InvalidObservationPid,
    InvalidCgroupClass,
    InvalidSystemdUnit,
    InvalidSocketGeneration,
    LoopbackHttpForbiddenInEnforce,
    MissingPidfdVerification,
    UidNotAdmitted,
    CgroupNotAdmitted,
    UnitNotAdmitted,
    StaleSocketGeneration,
    MissingCapabilityProof,
    CapabilityHolderUidMismatch,
    CapabilityHolderUnitMismatch,
    InvalidRequestedPort,
}

impl LocalPeerCredIssue {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidProfile => "local-unix-peercred-invalid-profile",
            Self::InvalidPolicyBounds => "local-unix-peercred-invalid-policy-bounds",
            Self::InvalidObservationSchema => "local-unix-peercred-invalid-observation-schema",
            Self::InvalidObservationPid => "local-unix-peercred-invalid-pid",
            Self::InvalidCgroupClass => "local-unix-peercred-invalid-cgroup-class",
            Self::InvalidSystemdUnit => "local-unix-peercred-invalid-systemd-unit",
            Self::InvalidSocketGeneration => "local-unix-peercred-invalid-socket-generation",
            Self::LoopbackHttpForbiddenInEnforce => "local-unix-peercred-loopback-http-forbidden",
            Self::MissingPidfdVerification => "local-unix-peercred-missing-pidfd-verification",
            Self::UidNotAdmitted => "local-unix-peercred-uid-not-admitted",
            Self::CgroupNotAdmitted => "local-unix-peercred-cgroup-not-admitted",
            Self::UnitNotAdmitted => "local-unix-peercred-unit-not-admitted",
            Self::StaleSocketGeneration => "local-unix-peercred-stale-socket-generation",
            Self::MissingCapabilityProof => "local-unix-peercred-missing-capability-proof",
            Self::CapabilityHolderUidMismatch => "local-unix-peercred-holder-uid-mismatch",
            Self::CapabilityHolderUnitMismatch => "local-unix-peercred-holder-unit-mismatch",
            Self::InvalidRequestedPort => "local-unix-peercred-invalid-requested-port",
        }
    }
}

/// Canonical redacted receipt emitted when local `AF_UNIX` peer provenance and capability
/// binding pass admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAdmissionReceipt {
    pub schema: String,
    pub profile_id: String,
    pub verified_uid: u32,
    pub verified_gid: u32,
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub socket_generation: u64,
    pub auth_mechanism: LocalPeerAuthMechanism,
    pub requested_port: String,
    pub capability_proof_ref: String,
    pub receipt_ref: String,
}

/// Explicit non-claims preserved by `molten.fabric.local-unix-peercred.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalPeerCredNonClaim {
    OsIdentityNeverGrantsAmbientAuthority,
    NoRawFileDescriptorOrHostPathExposure,
    NoNetworkReachabilityClaim,
}

/// Complete non-claim set enforced for local `AF_UNIX` peer credential transport.
pub const LOCAL_PEER_CRED_NON_CLAIMS: [LocalPeerCredNonClaim; 3] = [
    LocalPeerCredNonClaim::OsIdentityNeverGrantsAmbientAuthority,
    LocalPeerCredNonClaim::NoRawFileDescriptorOrHostPathExposure,
    LocalPeerCredNonClaim::NoNetworkReachabilityClaim,
];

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
        || policy.allowed_cgroup_prefixes.is_empty()
        || (policy.allowed_cgroup_prefixes.len() as u64) > MAX_LOCAL_PEER_POLICY_ENTRIES
        || policy.allowed_units.is_empty()
        || (policy.allowed_units.len() as u64) > MAX_LOCAL_PEER_POLICY_ENTRIES
    {
        return Err(LocalPeerCredIssue::InvalidPolicyBounds);
    }
    if policy.allowed_cgroup_prefixes.iter().any(|prefix| !is_valid_cgroup_class_ref(prefix)) {
        return Err(LocalPeerCredIssue::InvalidCgroupClass);
    }
    if policy.allowed_units.iter().any(|unit| !is_valid_unit_ref(unit)) {
        return Err(LocalPeerCredIssue::InvalidSystemdUnit);
    }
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
    if !policy
        .allowed_cgroup_prefixes
        .iter()
        .any(|prefix| cgroup_matches_prefix(&observation.cgroup_class_ref, prefix))
    {
        return Err(LocalPeerCredIssue::CgroupNotAdmitted);
    }
    if !policy.allowed_units.iter().any(|unit| unit == &observation.systemd_unit_ref) {
        return Err(LocalPeerCredIssue::UnitNotAdmitted);
    }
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

fn cgroup_matches_prefix(cgroup_class_ref: &str, allowed_prefix: &str) -> bool {
    if cgroup_class_ref == allowed_prefix {
        return true;
    }
    let Some(rest) = cgroup_class_ref.strip_prefix(allowed_prefix) else {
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
) -> String {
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
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP_PROOF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

    fn sample_policy(mode: LocalTransportEnforcementMode) -> LocalPeerAdmissionPolicy {
        LocalPeerAdmissionPolicy {
            profile_id: LOCAL_UNIX_PEERCRED_PROFILE.to_string(),
            allowed_uids: vec![1000],
            allowed_cgroup_prefixes: vec!["system.slice/aspen-agent.service".to_string()],
            allowed_units: vec!["aspen-agent.service".to_string()],
            expected_socket_generation: 7,
            requires_pidfd_verification: true,
            enforcement_mode: mode,
        }
    }

    fn sample_observation() -> LocalPeerCredentialObservation {
        LocalPeerCredentialObservation {
            schema: LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_string(),
            uid: 1000,
            gid: 1000,
            pid: 4242,
            cgroup_class_ref: "system.slice/aspen-agent.service".to_string(),
            systemd_unit_ref: "aspen-agent.service".to_string(),
            socket_generation: 7,
            auth_mechanism: LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        }
    }

    fn sample_capability() -> LocalPeerCapabilityBinding {
        LocalPeerCapabilityBinding {
            capability_proof_ref: CAP_PROOF.to_string(),
            holder_uid: 1000,
            holder_unit_ref: "aspen-agent.service".to_string(),
            requested_port: "molten.fabric.control.v1".to_string(),
        }
    }

    // r[verify molten.fabric_transport.local_unix_peercred_transport]
    #[test]
    fn local_unix_peercred_admits_matching_provenance_and_capability() {
        let policy = sample_policy(LocalTransportEnforcementMode::Enforce);
        let obs = sample_observation();
        let cap = sample_capability();
        let receipt = admit_local_unix_peer(&policy, &obs, &cap).expect("matching local peer should admit");
        assert_eq!(receipt.profile_id, LOCAL_UNIX_PEERCRED_PROFILE);
        assert_eq!(receipt.verified_uid, 1000);
        assert_eq!(receipt.socket_generation, 7);
        assert!(crate::shared::is_canonical_blake3_ref(&receipt.receipt_ref));
        assert!(
            validate_local_listener_binding(
                LocalListenerBindingKind::AfUnixPeerCred,
                LocalTransportEnforcementMode::Enforce
            )
            .is_ok()
        );
    }

    // r[verify molten.fabric_transport.local_unix_peercred_transport]
    #[test]
    fn local_unix_peercred_rejects_loopback_http_cross_uid_raced_pidfd_and_missing_cap() {
        assert_eq!(
            validate_local_listener_binding(
                LocalListenerBindingKind::LoopbackHttpLegacy,
                LocalTransportEnforcementMode::Enforce,
            ),
            Err(LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
        );

        let policy = sample_policy(LocalTransportEnforcementMode::Enforce);

        let mut wrong_uid = sample_observation();
        wrong_uid.uid = 2000;
        assert_eq!(
            admit_local_unix_peer(&policy, &wrong_uid, &sample_capability()),
            Err(LocalPeerCredIssue::UidNotAdmitted)
        );

        let mut unverified_pidfd = sample_observation();
        unverified_pidfd.is_pidfd_verified = false;
        assert_eq!(
            admit_local_unix_peer(&policy, &unverified_pidfd, &sample_capability()),
            Err(LocalPeerCredIssue::MissingPidfdVerification)
        );

        let mut missing_cap = sample_capability();
        missing_cap.capability_proof_ref = "not-a-blake3-ref".to_string();
        assert_eq!(
            admit_local_unix_peer(&policy, &sample_observation(), &missing_cap),
            Err(LocalPeerCredIssue::MissingCapabilityProof)
        );

        let mut wrong_holder = sample_capability();
        wrong_holder.holder_unit_ref = "other.service".to_string();
        assert_eq!(
            admit_local_unix_peer(&policy, &sample_observation(), &wrong_holder),
            Err(LocalPeerCredIssue::CapabilityHolderUnitMismatch)
        );

        let mut traversal_cgroup = sample_observation();
        traversal_cgroup.cgroup_class_ref = "system.slice/../user.slice".to_string();
        assert_eq!(
            admit_local_unix_peer(&policy, &traversal_cgroup, &sample_capability()),
            Err(LocalPeerCredIssue::InvalidCgroupClass)
        );
    }
}

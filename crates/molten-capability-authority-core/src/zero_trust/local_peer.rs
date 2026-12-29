//! Pure `#![no_std]` local `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` authority-binding laws
//! (Zero-Trust `t1`).
//!
//! Binds kernel-verified `UID`/`GID`/`cgroup`/`unit`/`socket_generation` observations from
//! [`molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation`] to
//! explicit capability holder claims admitted via [`crate::credential::tokens::admit_capability`].
//! OS identity alone NEVER grants ambient authority.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_core::fabric_transport::local_unix_peercred::LOCAL_PEER_CRED_NON_CLAIMS;
use molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_PROFILE;
use molten_core::fabric_transport::local_unix_peercred::LocalListenerBindingKind;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerAdmissionPolicy;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerAuthMechanism;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerCredNonClaim;
use molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation;
use molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode;
use molten_core::fabric_transport::local_unix_peercred::admit_local_unix_peer;
use molten_core::fabric_transport::local_unix_peercred::validate_local_listener_binding;
use molten_preserves_core::build;
use molten_preserves_core::identity::validate_ref;
use molten_preserves_core::model::PackedValue;

use crate::credential::tokens::CapabilityProofset;
use crate::credential::tokens::CapabilityRequest;
use crate::credential::tokens::DECISION_PASS;
use crate::credential::tokens::admit_capability;
use crate::credential::tokens::capability_proofset_value;
use crate::denial::AuthorityError;

/// Canonical schema tag for [`LocalPeerAuthorityReceipt`].
pub const LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA: &str = "molten.authority.local-unix-peercred-receipt.v1";
/// Maximum admitted `(uid, unit, holder_ref)` bindings per local peer authority policy.
pub const MAX_LOCAL_PEER_HOLDER_BINDINGS: usize = 256;

/// Admitted mapping between a kernel-verified local OS principal (`uid`, optional `gid`,
/// `systemd_unit_ref`) and its explicit capability `holder_ref` + allowed fabric ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerHolderBinding {
    pub uid: u32,
    pub required_gid: Option<u32>,
    pub systemd_unit_ref: String,
    pub holder_ref: String,
    pub allowed_ports: Vec<String>,
}

/// Complete authority policy combining transport-level `SO_PEERCRED`/`SO_PEERPIDFD` rules with
/// capability holder bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityPolicy {
    pub transport_policy: LocalPeerAdmissionPolicy,
    pub holder_bindings: Vec<LocalPeerHolderBinding>,
    pub required_policy_refs: Vec<String>,
}

/// Complete local peer admission input combining kernel observation, capability binding, and
/// explicit [`CapabilityProofset`] + [`CapabilityRequest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityRequest {
    pub observation: LocalPeerCredentialObservation,
    pub capability_binding: LocalPeerCapabilityBinding,
    pub proofset: Option<CapabilityProofset>,
    pub capability_request: Option<CapabilityRequest>,
}

/// Exact typed denial reasons for local `AF_UNIX` peer authority verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalPeerAuthorityError {
    TransportPolicyDenied(LocalPeerCredIssue),
    InvalidHolderPolicyBounds,
    InvalidHolderRef,
    HolderBindingNotAdmitted,
    GidNotAdmitted { expected: u32, actual: u32 },
    PortNotAdmittedForHolder,
    AmbientOsIdentityForbidden,
    HolderRefMismatch,
    CapabilityProofRefMismatch,
    RequiredPolicyRefMissing,
    CapabilityProofsetDenied(Vec<String>),
    AuthorityKernel(AuthorityError),
}

impl From<AuthorityError> for LocalPeerAuthorityError {
    fn from(err: AuthorityError) -> Self {
        Self::AuthorityKernel(err)
    }
}

impl core::fmt::Display for LocalPeerAuthorityError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TransportPolicyDenied(issue) => write!(f, "local AF_UNIX transport policy denied: {}", issue.code()),
            Self::InvalidHolderPolicyBounds => f.write_str("local peer authority holder_bindings bounds invalid"),
            Self::InvalidHolderRef => f.write_str("local peer holder_ref is not a canonical blake3 ref"),
            Self::HolderBindingNotAdmitted => f.write_str("no admitted holder binding matches verified (uid, unit)"),
            Self::GidNotAdmitted { expected, actual } => {
                write!(f, "verified peer gid {actual} does not match admitted gid {expected}")
            }
            Self::PortNotAdmittedForHolder => {
                f.write_str("requested fabric port is not admitted for local peer holder")
            }
            Self::AmbientOsIdentityForbidden => f.write_str(
                "OS peer credentials alone cannot grant ambient authority; explicit capability proofset required",
            ),
            Self::HolderRefMismatch => {
                f.write_str("presented capability holder_ref does not match kernel-verified local peer binding")
            }
            Self::CapabilityProofRefMismatch => {
                f.write_str("capability_binding.capability_proof_ref does not match canonical capability proofset ref")
            }
            Self::RequiredPolicyRefMissing => {
                f.write_str("capability proofset omits required local peer authority policy_ref")
            }
            Self::CapabilityProofsetDenied(diags) => {
                write!(f, "capability proofset denied local peer request: {}", diags.join("; "))
            }
            Self::AuthorityKernel(err) => core::fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for LocalPeerAuthorityError {}

/// Non-constructible proof witness proving a local `AF_UNIX` peer passed BOTH kernel
/// `SO_PEERCRED`/`SO_PEERPIDFD` provenance checks AND explicit capability proofset admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedLocalPeerSessionWitness {
    verified_uid: u32,
    verified_gid: u32,
    cgroup_class_ref: String,
    systemd_unit_ref: String,
    socket_generation: u64,
    auth_mechanism: LocalPeerAuthMechanism,
    holder_ref: String,
    requested_port: String,
    capability_proof_ref: String,
    receipt_ref: String,
}

impl VerifiedLocalPeerSessionWitness {
    #[must_use]
    pub const fn verified_uid(&self) -> u32 {
        self.verified_uid
    }

    #[must_use]
    pub const fn verified_gid(&self) -> u32 {
        self.verified_gid
    }

    #[must_use]
    pub fn cgroup_class_ref(&self) -> &str {
        &self.cgroup_class_ref
    }

    #[must_use]
    pub fn systemd_unit_ref(&self) -> &str {
        &self.systemd_unit_ref
    }

    #[must_use]
    pub const fn socket_generation(&self) -> u64 {
        self.socket_generation
    }

    #[must_use]
    pub const fn auth_mechanism(&self) -> LocalPeerAuthMechanism {
        self.auth_mechanism
    }

    #[must_use]
    pub fn holder_ref(&self) -> &str {
        &self.holder_ref
    }

    #[must_use]
    pub fn requested_port(&self) -> &str {
        &self.requested_port
    }

    #[must_use]
    pub fn capability_proof_ref(&self) -> &str {
        &self.capability_proof_ref
    }

    #[must_use]
    pub fn receipt_ref(&self) -> &str {
        &self.receipt_ref
    }
}

/// Canonical redacted Preserves receipt emitted upon verified local `AF_UNIX` peer admission.
///
/// Never exposes raw file descriptors (`pidfd`) or ambient host filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityReceipt {
    pub schema: String,
    pub profile_id: String,
    pub verified_uid: u32,
    pub verified_gid: u32,
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub socket_generation: u64,
    pub holder_ref: String,
    pub requested_port: String,
    pub capability_proof_ref: String,
    pub capability_admission_receipt_ref: String,
    pub non_claims: Vec<LocalPeerCredNonClaim>,
    pub value: PackedValue,
    pub receipt_ref: String,
}

/// Evaluates whether `binding_kind` is allowed under `mode` (rejecting legacy loopback HTTP in
/// `Enforce` fail-closed).
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn validate_local_listener_binding_policy(
    binding_kind: LocalListenerBindingKind,
    mode: LocalTransportEnforcementMode,
) -> core::result::Result<(), LocalPeerAuthorityError> {
    validate_local_listener_binding(binding_kind, mode).map_err(LocalPeerAuthorityError::TransportPolicyDenied)
}

/// Pure `#![no_std]` local `AF_UNIX` peer credential + capability holder admission check.
///
/// Verifies:
/// 1. Kernel `SO_PEERCRED`/`SO_PEERPIDFD` observation passes `molten-core` transport policy.
/// 2. `(uid, gid, systemd_unit_ref)` matches an admitted [`LocalPeerHolderBinding`] permitting the
///    requested port.
/// 3. Explicit [`CapabilityProofset`] and [`CapabilityRequest`] are present (OS identity NEVER
///    grants ambient authority!), bound to `holder_ref` and `capability_proof_ref`, include every
///    required policy ref, and pass [`admit_capability`] with `decision == "pass"`.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn admit_local_unix_peer_authority(
    policy: &LocalPeerAuthorityPolicy,
    request: &LocalPeerAuthorityRequest,
) -> core::result::Result<(VerifiedLocalPeerSessionWitness, LocalPeerAuthorityReceipt), LocalPeerAuthorityError> {
    validate_holder_policy(policy)?;

    // 1. Validate kernel observation + transport policy + capability binding shape.
    let transport_receipt =
        admit_local_unix_peer(&policy.transport_policy, &request.observation, &request.capability_binding)
            .map_err(LocalPeerAuthorityError::TransportPolicyDenied)?;

    // 2. Match verified (uid, unit) to an explicit admitted holder binding and verify GID + port.
    let holder_binding = resolve_holder_binding(policy, &request.observation, &request.capability_binding)?;

    // 3. Enforce identity separation: OS peer credentials alone NEVER grant ambient authority.
    let (Some(proofset), Some(cap_request)) = (&request.proofset, &request.capability_request) else {
        return Err(LocalPeerAuthorityError::AmbientOsIdentityForbidden);
    };
    if proofset.holder_ref != holder_binding.holder_ref || cap_request.holder_ref != holder_binding.holder_ref {
        return Err(LocalPeerAuthorityError::HolderRefMismatch);
    }
    for req_policy in &policy.required_policy_refs {
        if !proofset.policy_refs.contains(req_policy) {
            return Err(LocalPeerAuthorityError::RequiredPolicyRefMissing);
        }
    }

    let proofset_val = capability_proofset_value(proofset)?;
    let canonical_proofset_ref = build::canonical_hash(&proofset_val);
    if request.capability_binding.capability_proof_ref != canonical_proofset_ref {
        return Err(LocalPeerAuthorityError::CapabilityProofRefMismatch);
    }

    let cap_receipt = admit_capability(proofset, cap_request)?;
    if cap_receipt.decision != DECISION_PASS {
        return Err(LocalPeerAuthorityError::CapabilityProofsetDenied(cap_receipt.diagnostics));
    }

    let receipt = build_local_peer_receipt(
        &transport_receipt.receipt_ref,
        &request.observation,
        &request.capability_binding,
        &holder_binding.holder_ref,
        &cap_receipt.receipt_ref,
    );
    let witness = VerifiedLocalPeerSessionWitness {
        verified_uid: request.observation.uid,
        verified_gid: request.observation.gid,
        cgroup_class_ref: request.observation.cgroup_class_ref.clone(),
        systemd_unit_ref: request.observation.systemd_unit_ref.clone(),
        socket_generation: request.observation.socket_generation,
        auth_mechanism: request.observation.auth_mechanism,
        holder_ref: holder_binding.holder_ref.clone(),
        requested_port: request.capability_binding.requested_port.clone(),
        capability_proof_ref: request.capability_binding.capability_proof_ref.clone(),
        receipt_ref: receipt.receipt_ref.clone(),
    };
    Ok((witness, receipt))
}

fn validate_holder_policy(policy: &LocalPeerAuthorityPolicy) -> core::result::Result<(), LocalPeerAuthorityError> {
    if policy.holder_bindings.is_empty() || policy.holder_bindings.len() > MAX_LOCAL_PEER_HOLDER_BINDINGS {
        return Err(LocalPeerAuthorityError::InvalidHolderPolicyBounds);
    }
    for binding in &policy.holder_bindings {
        if validate_ref(&binding.holder_ref).is_err() {
            return Err(LocalPeerAuthorityError::InvalidHolderRef);
        }
        if binding.allowed_ports.is_empty() {
            return Err(LocalPeerAuthorityError::InvalidHolderPolicyBounds);
        }
    }
    for req_pol in &policy.required_policy_refs {
        if validate_ref(req_pol).is_err() {
            return Err(LocalPeerAuthorityError::InvalidHolderPolicyBounds);
        }
    }
    Ok(())
}

fn resolve_holder_binding<'a>(
    policy: &'a LocalPeerAuthorityPolicy,
    obs: &LocalPeerCredentialObservation,
    cap: &LocalPeerCapabilityBinding,
) -> core::result::Result<&'a LocalPeerHolderBinding, LocalPeerAuthorityError> {
    let Some(binding) = policy
        .holder_bindings
        .iter()
        .find(|b| b.uid == obs.uid && b.systemd_unit_ref == obs.systemd_unit_ref)
    else {
        return Err(LocalPeerAuthorityError::HolderBindingNotAdmitted);
    };
    if let Some(expected_gid) = binding.required_gid
        && obs.gid != expected_gid
    {
        return Err(LocalPeerAuthorityError::GidNotAdmitted {
            expected: expected_gid,
            actual: obs.gid,
        });
    }
    if !binding.allowed_ports.iter().any(|p| p == &cap.requested_port) {
        return Err(LocalPeerAuthorityError::PortNotAdmittedForHolder);
    }
    Ok(binding)
}

fn build_local_peer_receipt(
    transport_receipt_ref: &str,
    obs: &LocalPeerCredentialObservation,
    cap: &LocalPeerCapabilityBinding,
    holder_ref: &str,
    cap_admission_receipt_ref: &str,
) -> LocalPeerAuthorityReceipt {
    let value = build::record("local-unix-peercred-authority-receipt-v1", vec![
        build::string(LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA),
        build::record("profile", vec![build::string(LOCAL_UNIX_PEERCRED_PROFILE)]),
        build::record("transport-receipt-ref", vec![build::string(transport_receipt_ref)]),
        build::record("uid", vec![build::u64_value(u64::from(obs.uid))]),
        build::record("gid", vec![build::u64_value(u64::from(obs.gid))]),
        build::record("cgroup-class-ref", vec![build::string(&obs.cgroup_class_ref)]),
        build::record("systemd-unit-ref", vec![build::string(&obs.systemd_unit_ref)]),
        build::record("socket-generation", vec![build::u64_value(obs.socket_generation)]),
        build::record("auth-mechanism", vec![build::string(obs.auth_mechanism.as_str())]),
        build::record("holder-ref", vec![build::string(holder_ref)]),
        build::record("requested-port", vec![build::string(&cap.requested_port)]),
        build::record("capability-proof-ref", vec![build::string(&cap.capability_proof_ref)]),
        build::record("capability-admission-receipt-ref", vec![build::string(cap_admission_receipt_ref)]),
    ]);
    let receipt_ref = build::canonical_hash(&value);
    LocalPeerAuthorityReceipt {
        schema: String::from(LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA),
        profile_id: String::from(LOCAL_UNIX_PEERCRED_PROFILE),
        verified_uid: obs.uid,
        verified_gid: obs.gid,
        cgroup_class_ref: obs.cgroup_class_ref.clone(),
        systemd_unit_ref: obs.systemd_unit_ref.clone(),
        socket_generation: obs.socket_generation,
        holder_ref: String::from(holder_ref),
        requested_port: cap.requested_port.clone(),
        capability_proof_ref: cap.capability_proof_ref.clone(),
        capability_admission_receipt_ref: String::from(cap_admission_receipt_ref),
        non_claims: LOCAL_PEER_CRED_NON_CLAIMS.to_vec(),
        value,
        receipt_ref,
    }
}

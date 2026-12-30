//! Admission checks and Preserves receipt encoding for local `AF_UNIX` peer authority.

use super::*;

/// Evaluates whether `binding_kind` is allowed under `mode` (rejecting legacy loopback HTTP in
/// `Enforce` fail-closed).
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn validate_local_listener_binding_policy(
    binding_kind: molten_core::fabric_transport::local_unix_peercred::LocalListenerBindingKind,
    mode: molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode,
) -> core::result::Result<(), LocalPeerAuthorityError> {
    molten_core::fabric_transport::local_unix_peercred::validate_local_listener_binding(binding_kind, mode)
        .map_err(LocalPeerAuthorityError::TransportPolicyDenied)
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
    let transport_receipt = molten_core::fabric_transport::local_unix_peercred::admit_local_unix_peer(
        &policy.transport_policy,
        &request.observation,
        &request.capability_binding,
    )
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

    let proofset_val = crate::credential::tokens::capability_proofset_value(proofset)?;
    let canonical_proofset_ref = molten_preserves_core::build::canonical_hash(&proofset_val);
    if request.capability_binding.capability_proof_ref != canonical_proofset_ref {
        return Err(LocalPeerAuthorityError::CapabilityProofRefMismatch);
    }

    let cap_receipt = crate::credential::tokens::admit_capability(proofset, cap_request)?;
    if cap_receipt.decision != crate::credential::tokens::DECISION_PASS {
        return Err(LocalPeerAuthorityError::CapabilityProofsetDenied(cap_receipt.diagnostics));
    }

    let receipt = build_local_peer_receipt(&LocalPeerReceiptInput {
        transport_receipt_ref: &transport_receipt.receipt_ref,
        obs: &request.observation,
        cap: &request.capability_binding,
        holder_ref: &holder_binding.holder_ref,
        cap_admission_receipt_ref: &cap_receipt.receipt_ref,
    });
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
        if molten_preserves_core::identity::validate_ref(&binding.holder_ref).is_err() {
            return Err(LocalPeerAuthorityError::InvalidHolderRef);
        }
        if binding.allowed_ports.is_empty() {
            return Err(LocalPeerAuthorityError::InvalidHolderPolicyBounds);
        }
    }
    for req_pol in &policy.required_policy_refs {
        if molten_preserves_core::identity::validate_ref(req_pol).is_err() {
            return Err(LocalPeerAuthorityError::InvalidHolderPolicyBounds);
        }
    }
    Ok(())
}

fn resolve_holder_binding<'a>(
    policy: &'a LocalPeerAuthorityPolicy,
    obs: &molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation,
    cap: &molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding,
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

struct LocalPeerReceiptInput<'a> {
    transport_receipt_ref: &'a str,
    obs: &'a molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation,
    cap: &'a molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding,
    holder_ref: &'a str,
    cap_admission_receipt_ref: &'a str,
}

fn build_local_peer_receipt(input: &LocalPeerReceiptInput<'_>) -> LocalPeerAuthorityReceipt {
    let LocalPeerReceiptInput {
        transport_receipt_ref,
        obs,
        cap,
        holder_ref,
        cap_admission_receipt_ref,
    } = input;
    let value = molten_preserves_core::build::record("local-unix-peercred-authority-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("profile", alloc::vec![molten_preserves_core::build::string(
            molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_PROFILE
        )]),
        molten_preserves_core::build::record("transport-receipt-ref", alloc::vec![
            molten_preserves_core::build::string(transport_receipt_ref)
        ]),
        molten_preserves_core::build::record("uid", alloc::vec![molten_preserves_core::build::u64_value(u64::from(
            obs.uid
        ))]),
        molten_preserves_core::build::record("gid", alloc::vec![molten_preserves_core::build::u64_value(u64::from(
            obs.gid
        ))]),
        molten_preserves_core::build::record("cgroup-class-ref", alloc::vec![molten_preserves_core::build::string(
            &obs.cgroup_class_ref
        )]),
        molten_preserves_core::build::record("systemd-unit-ref", alloc::vec![molten_preserves_core::build::string(
            &obs.systemd_unit_ref
        )]),
        molten_preserves_core::build::record("socket-generation", alloc::vec![
            molten_preserves_core::build::u64_value(obs.socket_generation)
        ]),
        molten_preserves_core::build::record("auth-mechanism", alloc::vec![molten_preserves_core::build::string(
            obs.auth_mechanism.as_str()
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            holder_ref
        )]),
        molten_preserves_core::build::record("requested-port", alloc::vec![molten_preserves_core::build::string(
            &cap.requested_port
        )]),
        molten_preserves_core::build::record("capability-proof-ref", alloc::vec![
            molten_preserves_core::build::string(&cap.capability_proof_ref)
        ]),
        molten_preserves_core::build::record("capability-admission-receipt-ref", alloc::vec![
            molten_preserves_core::build::string(cap_admission_receipt_ref)
        ]),
    ]);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
    LocalPeerAuthorityReceipt {
        schema: alloc::string::String::from(LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA),
        profile_id: alloc::string::String::from(
            molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_PROFILE,
        ),
        verified_uid: obs.uid,
        verified_gid: obs.gid,
        cgroup_class_ref: obs.cgroup_class_ref.clone(),
        systemd_unit_ref: obs.systemd_unit_ref.clone(),
        socket_generation: obs.socket_generation,
        holder_ref: alloc::string::String::from(*holder_ref),
        requested_port: cap.requested_port.clone(),
        capability_proof_ref: cap.capability_proof_ref.clone(),
        capability_admission_receipt_ref: alloc::string::String::from(*cap_admission_receipt_ref),
        non_claims: molten_core::fabric_transport::local_unix_peercred::LOCAL_PEER_CRED_NON_CLAIMS.to_vec(),
        value,
        receipt_ref,
    }
}

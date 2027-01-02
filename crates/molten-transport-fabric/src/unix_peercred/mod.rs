//! Canonical Preserves framing, receipt projection, and fail-closed preflight admission for
//! Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` local transport
//! (`molten.fabric.local-unix-peercred.v1`).
// r[impl molten.fabric_transport.local_unix_peercred_transport]

/// Canonical schema tag for local `AF_UNIX` capability-binding handshake frames.
pub const LOCAL_UNIX_PEERCRED_HANDSHAKE_SCHEMA: &str = "molten.fabric.local-unix-peercred-handshake.v1";
/// Canonical schema tag for local `AF_UNIX` admission denial receipts.
pub const LOCAL_UNIX_PEERCRED_DENIAL_SCHEMA: &str = "molten.fabric.local-unix-peercred-denial.v1";
/// Maximum canonical packed Preserves byte length for a local `AF_UNIX` handshake frame.
pub const MAX_LOCAL_UNIX_HANDSHAKE_BYTES: u64 = 8_192;

const LOCAL_UNIX_HANDSHAKE_RECORD_LABEL: &str = "local-unix-peercred-handshake-v1";
const LOCAL_UNIX_DENIAL_DOMAIN: &str = "molten.fabric.local-unix-peercred-denial.v1";

/// Client handshake frame sent over an accepted `AF_UNIX` stream binding the socket generation
/// and explicit scoped capability proofset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalUnixHandshakeFrame {
    pub socket_generation: u64,
    pub capability: molten_core::fabric_transport::LocalPeerCapabilityBinding,
}

/// Canonical Preserves admission result for an authenticated local `AF_UNIX` peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalLocalPeerAdmission {
    pub receipt: molten_core::fabric_transport::LocalPeerAdmissionReceipt,
    pub value: preserves::IOValue,
}

/// Canonical Preserves denial receipt carrying the exact typed [`LocalPeerCredIssue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalLocalPeerDenial {
    pub issue: molten_core::fabric_transport::LocalPeerCredIssue,
    pub detail: String,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
}

/// Validate a local listener binding class against `mode`, returning a canonical denial receipt
/// if unauthenticated loopback HTTP is attempted in `Enforce` mode.
///
/// # Errors
/// Returns [`CanonicalLocalPeerDenial`] with [`LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce`]
/// when loopback HTTP is requested in `Enforce` mode.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn preflight_local_listener_binding(
    binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
    mode: molten_core::fabric_transport::LocalTransportEnforcementMode,
) -> Result<(), Box<CanonicalLocalPeerDenial>> {
    molten_core::fabric_transport::validate_local_listener_binding(binding_kind, mode).map_err(|issue| {
        Box::new(build_local_peer_denial(
            issue,
            "unauthenticated loopback HTTP listener is forbidden in Enforce mode",
        ))
    })
}

/// Encode a [`LocalUnixHandshakeFrame`] into strict canonical packed Preserves bytes.
///
/// # Errors
/// Returns [`LocalPeerCredIssue::MissingCapabilityProof`] if encoding fails.
pub fn encode_local_unix_handshake(
    frame: &LocalUnixHandshakeFrame,
) -> Result<Vec<u8>, molten_core::fabric_transport::LocalPeerCredIssue> {
    let packed = molten_preserves_core::build::record(LOCAL_UNIX_HANDSHAKE_RECORD_LABEL, vec![
        molten_preserves_core::build::string(LOCAL_UNIX_PEERCRED_HANDSHAKE_SCHEMA),
        molten_preserves_core::build::u64_value(frame.socket_generation),
        molten_preserves_core::build::string(&frame.capability.capability_proof_ref),
        molten_preserves_core::build::u64_value(u64::from(frame.capability.holder_uid)),
        molten_preserves_core::build::string(&frame.capability.holder_unit_ref),
        molten_preserves_core::build::string(&frame.capability.requested_port),
    ]);
    Ok(molten_preserves_core::writer::encode_canonical(&packed))
}

/// Decode a strict canonical packed Preserves [`LocalUnixHandshakeFrame`] under bounded decode
/// limits (rejecting annotations, trailing bytes, non-minimal encodings, or oversized payloads).
///
/// # Errors
/// Returns exact [`LocalPeerCredIssue`] variants on malformed or missing fields.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn decode_local_unix_handshake(
    bytes: &[u8],
) -> Result<LocalUnixHandshakeFrame, molten_core::fabric_transport::LocalPeerCredIssue> {
    let missing = molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof;
    if bytes.is_empty() {
        return Err(missing);
    }
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes: MAX_LOCAL_UNIX_HANDSHAKE_BYTES,
        max_depth: 8,
        max_nodes: 128,
        max_container_items: 32,
    };
    let value = molten_preserves_core::reader::decode_canonical(bytes, &limits).map_err(|_| missing)?;
    let molten_preserves_core::model::PackedValue::Record(rec) = value else {
        return Err(missing);
    };
    let molten_preserves_core::model::PackedValue::Symbol(label_sym) = rec.label.as_ref() else {
        return Err(missing);
    };
    let fields = &rec.fields;
    if label_sym != LOCAL_UNIX_HANDSHAKE_RECORD_LABEL || fields.len() != 6 {
        return Err(missing);
    }
    if expect_string(&fields[0], missing)? != LOCAL_UNIX_PEERCRED_HANDSHAKE_SCHEMA {
        return Err(missing);
    }
    let socket_generation =
        expect_u64(&fields[1], molten_core::fabric_transport::LocalPeerCredIssue::InvalidSocketGeneration)?;
    let capability_proof_ref = expect_string(&fields[2], missing)?;
    let uid_mismatch = molten_core::fabric_transport::LocalPeerCredIssue::CapabilityHolderUidMismatch;
    let holder_uid = u32::try_from(expect_u64(&fields[3], uid_mismatch)?).map_err(|_| uid_mismatch)?;
    let holder_unit_ref =
        expect_string(&fields[4], molten_core::fabric_transport::LocalPeerCredIssue::CapabilityHolderUnitMismatch)?;
    let requested_port =
        expect_string(&fields[5], molten_core::fabric_transport::LocalPeerCredIssue::InvalidRequestedPort)?;
    debug_assert_eq!(fields.len(), 6);
    debug_assert!(!bytes.is_empty());

    Ok(LocalUnixHandshakeFrame {
        socket_generation,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref,
            holder_uid,
            holder_unit_ref,
            requested_port,
        },
    })
}

/// Admit a local `AF_UNIX` peer observation and raw canonical Preserves capability handshake frame
/// against `policy`, returning either a canonical redacted Preserves admission receipt or a typed
/// denial receipt.
///
/// # Errors
/// Returns [`CanonicalLocalPeerDenial`] with the exact [`LocalPeerCredIssue`] variant.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn admit_local_unix_request(
    policy: &molten_core::fabric_transport::LocalPeerAdmissionPolicy,
    observation: &molten_core::fabric_transport::LocalPeerCredentialObservation,
    handshake: &LocalUnixHandshakeFrame,
) -> Result<CanonicalLocalPeerAdmission, Box<CanonicalLocalPeerDenial>> {
    if observation.socket_generation != handshake.socket_generation {
        return Err(Box::new(build_local_peer_denial(
            molten_core::fabric_transport::LocalPeerCredIssue::StaleSocketGeneration,
            "handshake socket generation does not match observed local listener generation",
        )));
    }
    let receipt = molten_core::fabric_transport::admit_local_unix_peer(policy, observation, &handshake.capability)
        .map_err(|issue| Box::new(build_local_peer_denial(issue, issue.code())))?;
    let value = project_local_peer_admission_receipt(&receipt);
    Ok(CanonicalLocalPeerAdmission { receipt, value })
}

/// Project a redacted [`LocalPeerAdmissionReceipt`] into a canonical Preserves `IOValue` with
/// explicit [`LOCAL_PEER_CRED_NON_CLAIMS`] and zero raw file descriptors or host paths.
#[must_use]
pub fn project_local_peer_admission_receipt(
    receipt: &molten_core::fabric_transport::LocalPeerAdmissionReceipt,
) -> preserves::IOValue {
    molten_preserves_shell::record("local-unix-peercred-receipt-v1", vec![
        molten_preserves_shell::string(&receipt.schema),
        kv("profile-id", molten_preserves_shell::string(&receipt.profile_id)),
        kv("verified-uid", molten_preserves_shell::u64_value(u64::from(receipt.verified_uid))),
        kv("verified-gid", molten_preserves_shell::u64_value(u64::from(receipt.verified_gid))),
        kv("cgroup-class-ref", molten_preserves_shell::string(&receipt.cgroup_class_ref)),
        kv("systemd-unit-ref", molten_preserves_shell::string(&receipt.systemd_unit_ref)),
        kv("socket-generation", molten_preserves_shell::u64_value(receipt.socket_generation)),
        kv("auth-mechanism", molten_preserves_shell::string(receipt.auth_mechanism.as_str())),
        kv("requested-port", molten_preserves_shell::string(&receipt.requested_port)),
        kv("capability-proof-ref", molten_preserves_shell::string(&receipt.capability_proof_ref)),
        kv("receipt-ref", molten_preserves_shell::string(&receipt.receipt_ref)),
        kv(
            "non-claims",
            molten_preserves_shell::sequence(
                molten_core::fabric_transport::LOCAL_PEER_CRED_NON_CLAIMS
                    .iter()
                    .map(|nc| molten_preserves_shell::string(non_claim_str(*nc)))
                    .collect(),
            ),
        ),
    ])
}

/// Build a canonical Preserves denial receipt for a failed local `AF_UNIX` admission check.
#[must_use]
pub fn build_local_peer_denial(
    issue: molten_core::fabric_transport::LocalPeerCredIssue,
    detail: &str,
) -> CanonicalLocalPeerDenial {
    let value = molten_preserves_shell::record("local-unix-peercred-denial-v1", vec![
        molten_preserves_shell::string(LOCAL_UNIX_PEERCRED_DENIAL_SCHEMA),
        kv(
            "profile-id",
            molten_preserves_shell::string(molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE),
        ),
        kv("issue-code", molten_preserves_shell::string(issue.code())),
        kv("detail", molten_preserves_shell::string(detail)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        molten_preserves_core::identity::domain_ref(LOCAL_UNIX_DENIAL_DOMAIN, issue.code().as_bytes()).into_string()
    });
    debug_assert!(!issue.code().is_empty());
    debug_assert!(!receipt_ref.is_empty());
    CanonicalLocalPeerDenial {
        issue,
        detail: detail.to_owned(),
        receipt_ref,
        value,
    }
}

const fn non_claim_str(nc: molten_core::fabric_transport::LocalPeerCredNonClaim) -> &'static str {
    type Kind = molten_core::fabric_transport::LocalPeerCredNonClaim;
    match nc {
        Kind::OsIdentityNeverGrantsAmbientAuthority => "os-identity-never-grants-ambient-authority",
        Kind::NoRawFileDescriptorOrHostPathExposure => "no-raw-fd-or-host-path-exposure",
        Kind::NoNetworkReachabilityClaim => "no-network-reachability-claim",
    }
}

fn kv(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

fn expect_string(
    value: &molten_preserves_core::model::PackedValue,
    err: molten_core::fabric_transport::LocalPeerCredIssue,
) -> Result<String, molten_core::fabric_transport::LocalPeerCredIssue> {
    value.as_str().map(str::to_owned).ok_or(err)
}

fn expect_u64(
    value: &molten_preserves_core::model::PackedValue,
    err: molten_core::fabric_transport::LocalPeerCredIssue,
) -> Result<u64, molten_core::fabric_transport::LocalPeerCredIssue> {
    let molten_preserves_core::model::PackedValue::SignedInteger(raw) = value else {
        return Err(err);
    };
    raw.to_u64().ok_or(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    const CAP_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

    #[test]
    fn handshake_roundtrip_and_canonical_admission_and_denial_receipts() {
        let frame = LocalUnixHandshakeFrame {
            socket_generation: 5,
            capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
                capability_proof_ref: CAP_REF.to_owned(),
                holder_uid: 1000,
                holder_unit_ref: String::from("aspen-agent.service"),
                requested_port: String::from("molten.fabric.control.v1"),
            },
        };
        let encoded = encode_local_unix_handshake(&frame).expect("encode handshake");
        let decoded = decode_local_unix_handshake(&encoded).expect("decode handshake");
        assert_eq!(decoded, frame);
        let policy = molten_core::fabric_transport::LocalPeerAdmissionPolicy {
            profile_id: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
            allowed_uids: vec![1000],
            allowed_cgroup_prefixes: vec![String::from("system.slice/aspen-agent.service")],
            allowed_units: vec![String::from("aspen-agent.service")],
            expected_socket_generation: 5,
            requires_pidfd_verification: true,
            enforcement_mode: molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
        };
        let obs = molten_core::fabric_transport::LocalPeerCredentialObservation {
            schema: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_owned(),
            uid: 1000,
            gid: 1000,
            pid: 9001,
            cgroup_class_ref: String::from("system.slice/aspen-agent.service"),
            systemd_unit_ref: String::from("aspen-agent.service"),
            socket_generation: 5,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        };
        let admitted = admit_local_unix_request(&policy, &obs, &decoded).expect("valid local request admits");
        assert_eq!(admitted.receipt.verified_uid, 1000);
        let loopback_err = preflight_local_listener_binding(
            molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy,
            molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
        )
        .expect_err("loopback HTTP must fail closed in Enforce");
        assert_eq!(
            loopback_err.issue,
            molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce
        );
        let empty_err = decode_local_unix_handshake(&[]).expect_err("empty handshake must fail closed");
        assert_eq!(empty_err, molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof);
    }
}

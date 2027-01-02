#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn executable_refs(evidence: &super::super::GuestExecutableEvidence) -> [(&'static str, &str); 14] {
    [
        ("executable-ref", &evidence.executable_ref),
        ("executable-bytes-ref", &evidence.executable_bytes_ref),
        ("artifact-kind-ref", &evidence.artifact_kind_ref),
        ("target-ref", &evidence.target_ref),
        ("dependency-closure-ref", &evidence.dependency_closure_ref),
        ("materialization-ref", &evidence.materialization_ref),
        ("provenance-ref", &evidence.provenance_ref),
        ("source-gate-ref", &evidence.source_gate_ref),
        ("policy-ref", &evidence.policy_ref),
        ("authority-ref", &evidence.authority_ref),
        ("resource-ref", &evidence.resource_ref),
        ("execution-profile-ref", &evidence.execution_profile_ref),
        ("manifest-ref", &evidence.manifest_ref),
        ("state-schema-ref", &evidence.state_schema_ref),
    ]
}

pub(super) fn ingress_refs(ingress: &super::super::GuestIngressEnvelope) -> [(&'static str, &str); 8] {
    [
        ("request-ref", &ingress.request_ref),
        ("endpoint-ref", &ingress.endpoint_ref),
        ("peer-ref", &ingress.peer_ref),
        ("manifest-ref", &ingress.manifest_ref),
        ("authority-ref", &ingress.authority_ref),
        ("policy-ref", &ingress.policy_ref),
        ("resource-ref", &ingress.resource_ref),
        ("payload-ref", &ingress.payload.value_ref),
    ]
}

pub(super) fn validate_token(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<super::GuestDaemonIssue>) {
    if value.is_empty() {
        issues.push(super::GuestDaemonIssue::EmptyField(field.0));
    } else if !super::super::super::valid_token(value) {
        issues.push(super::GuestDaemonIssue::MalformedToken {
            field: field.0,
            value: value.to_string(),
        });
    }
}

pub(super) fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<super::GuestDaemonIssue>) {
    if value.is_empty() {
        issues.push(super::GuestDaemonIssue::EmptyField(field.0));
    } else if !super::super::super::valid_ref(value) {
        issues.push(super::GuestDaemonIssue::MalformedRef {
            field: field.0,
            value: value.to_string(),
        });
    }
}

pub fn guest_identity_ref(parts: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"molten-native-host-v2\0");
    for part in parts {
        update_decimal_usize(&mut hasher, part.len());
        hasher.update(b":");
        hasher.update(part.as_bytes());
        hasher.update(b"\0");
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn update_decimal_usize(hasher: &mut blake3::Hasher, mut value: usize) {
    const MAX_USIZE_DECIMAL_DIGITS: usize = 20;
    const DECIMAL_BASE: usize = 10;
    const DIGITS: &[u8; DECIMAL_BASE] = b"0123456789";
    if value == 0 {
        hasher.update(b"0");
        return;
    }
    let mut buf = [0_u8; MAX_USIZE_DECIMAL_DIGITS];
    let mut start = MAX_USIZE_DECIMAL_DIGITS;
    while value > 0 {
        start = start.saturating_sub(1);
        if let (Some(slot), Some(digit)) = (buf.get_mut(start), DIGITS.get(value % DECIMAL_BASE)) {
            *slot = *digit;
        }
        value /= DECIMAL_BASE;
    }
    if let Some(slice) = buf.get(start..) {
        debug_assert!(!slice.is_empty());
        debug_assert_eq!(value, 0);
        hasher.update(slice);
    }
}

pub(super) fn validate_ingress_payload(
    profile: &super::super::AdmittedGuestDaemonProfile,
    ingress: &super::super::GuestIngressEnvelope,
) -> Vec<super::GuestDaemonIssue> {
    let mut issues = Vec::new();
    let maximum_payload_bytes =
        profile.profile.max_callback_input_bytes.min(profile.profile.max_materialized_value_bytes);
    match u64::try_from(ingress.payload.bytes.len()) {
        Ok(payload_bytes) => {
            if payload_bytes > maximum_payload_bytes {
                issues.push(super::GuestDaemonIssue::CallbackBytesExceeded {
                    actual: payload_bytes,
                    maximum: maximum_payload_bytes,
                });
            }
            if payload_bytes != ingress.accounted_bytes {
                issues.push(super::GuestDaemonIssue::AccountedBytesMismatch {
                    actual: payload_bytes,
                    accounted: ingress.accounted_bytes,
                });
            }
        }
        Err(_) => issues.push(super::GuestDaemonIssue::ByteCountOverflow("payload")),
    }
    let observed_payload_ref = format!("blake3:{}", blake3::hash(&ingress.payload.bytes).to_hex());
    if observed_payload_ref != ingress.payload.value_ref {
        issues.push(super::GuestDaemonIssue::ValueIdentityMismatch("payload"));
    }
    debug_assert!(maximum_payload_bytes <= profile.profile.max_callback_input_bytes);
    debug_assert!(observed_payload_ref == ingress.payload.value_ref || !issues.is_empty());
    issues
}

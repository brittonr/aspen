#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorityState {
    pub is_policy_allowed: bool,
    pub is_expired: bool,
    pub is_revoked: bool,
}

pub fn decide_authority(
    supplied: &super::AuthorityReferenceSet,
    expected: &super::AuthorityReferenceSet,
    state: AuthorityState,
) -> super::AuthorityDecision {
    let is_exact_roles_match = supplied == expected;
    let is_active = !state.is_expired && !state.is_revoked;
    if is_exact_roles_match && state.is_policy_allowed && is_active {
        super::AuthorityDecision::Allow
    } else {
        super::AuthorityDecision::Deny
    }
}

// r[impl molten.authority.nominal_references.evidence_core.replay]
pub fn historical_replay_is_evidence_only(references: &super::HistoricalReferenceSet) -> bool {
    !references.current_authority
}

// r[impl molten.authority.nominal_references.types.same_domain]
/// Requires a session-domain reference.
///
/// ```compile_fail
/// use molten_core::nominal::{AuthorityContextRef, SessionRef, require_session};
/// let context = AuthorityContextRef::new("context-a").unwrap();
/// let _: &SessionRef = require_session(&context);
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{EvidenceRef, PolicyRef};
/// let evidence = EvidenceRef::new("blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
/// let _: PolicyRef = evidence;
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{DelegationRef, RevocationRef};
/// let delegation = DelegationRef::new("blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
/// let _: RevocationRef = delegation;
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{AuthorityContextRef, KeyRef};
/// let key = KeyRef::new("blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
/// let _: AuthorityContextRef = key;
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{ArtifactRef, ReceiptRef};
/// let artifact = ArtifactRef::new("blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
/// let _: ReceiptRef = artifact;
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{OperationRef, ResourceRef};
/// let operation = OperationRef::new("operation-a").unwrap();
/// let _: ResourceRef = operation;
/// ```
///
/// ```compile_fail
/// use molten_core::nominal::{NodeRef, PrincipalRef};
/// let node = NodeRef::new("node-a").unwrap();
/// let _: PrincipalRef = node;
/// ```
pub const fn require_session(reference: &super::SessionRef) -> &super::SessionRef {
    reference
}

pub(super) fn validate_entity<D: super::ReferenceDomain>(value: &str) -> Result<(), super::ReferenceError> {
    if value.is_empty() {
        return Err(super::ReferenceError::Empty { domain: D::NAME });
    }
    if value.len() > super::MAX_ENTITY_REF_BYTES {
        return Err(super::ReferenceError::TooLong {
            domain: D::NAME,
            actual: value.len(),
            maximum: super::MAX_ENTITY_REF_BYTES,
        });
    }
    let is_valid = value.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/')
    });
    if !is_valid || value.starts_with(['-', '_', '.', ':', '/']) || value.ends_with(['-', '_', '.', ':', '/']) {
        return Err(super::ReferenceError::InvalidSpelling { domain: D::NAME });
    }
    Ok(())
}

pub(super) fn validate_canonical<D: super::ReferenceDomain>(value: &str) -> Result<(), super::ReferenceError> {
    let Some(hex) = value.strip_prefix(super::BLAKE3_PREFIX) else {
        return Err(super::ReferenceError::UnsupportedAlgorithm { domain: D::NAME });
    };
    if hex.len() != super::BLAKE3_HEX_BYTES {
        return Err(super::ReferenceError::WrongDigestLength {
            domain: D::NAME,
            actual: hex.len(),
            expected: super::BLAKE3_HEX_BYTES,
        });
    }
    if !hex.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')) {
        return Err(super::ReferenceError::InvalidSpelling { domain: D::NAME });
    }
    Ok(())
}

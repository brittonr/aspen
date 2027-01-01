use super::*;

pub(super) struct SignerObservationInput<'a> {
    pub(super) policy: &'a artifact_auth_core::AuthenticationPolicy,
    pub(super) claim: &'a molten_core::world_head::WorldHeadClaim,
    pub(super) statement: &'a artifact_auth_core::ArtifactStatement,
    pub(super) carrier: &'a super::super::WorldHeadSignatureCarrier,
}

/// Observes one signer without trusting unsigned carrier metadata.
///
/// Trust is the policy key whose identity, producer, and key id the signed statement carries; its
/// policy-bound key id names the role. Only a cryptographically verified, current, unrevoked,
/// role-bearing signer is offered to the authority port, which alone decides authority.
// r[impl molten.world_commit.world_head_truthful_receipts_and_verified_signers]
pub(super) fn signer_observation<P: WorldHeadSignerAuthorityPort + ?Sized>(
    input: SignerObservationInput<'_>,
    signer_authority: &mut P,
) -> molten_node_host::error::Result<molten_core::world_head::WorldHeadSignerObservation> {
    let SignerObservationInput {
        policy,
        claim,
        statement,
        carrier,
    } = input;
    let cryptographic =
        artifact_auth_ed25519::verify_statement(statement, &carrier.public_key_bytes, &carrier.signature_bytes);
    let trusted = policy.trusted_keys.iter().find(|trusted| {
        trusted.key_identity == statement.key_identity
            && trusted.producer_id == statement.producer_id
            && trusted.key_id == statement.key_id
    });
    let currentness = trusted.map(|trusted| trusted.currentness);
    let is_current = matches!(
        currentness,
        Some(artifact_auth_core::KeyCurrentness::Current | artifact_auth_core::KeyCurrentness::VerificationOverlap)
    );
    let is_revoked = matches!(currentness, Some(artifact_auth_core::KeyCurrentness::Revoked));
    let role = trusted.and_then(|trusted| super::super::world_head_signer_role(&trusted.key_id));
    let key_identity_ref = format!("blake3:{}", statement.key_identity.digest_hex);
    let is_authority_admitted = match (trusted, role) {
        (Some(trusted), Some(role)) if cryptographic.verified && is_current && !is_revoked => signer_authority
            .signer_authority(claim, &super::super::WorldHeadVerifiedSigner {
                key_identity_ref: &key_identity_ref,
                producer_id: &trusted.producer_id,
                key_id: &trusted.key_id,
                role,
            })
            .map_err(port_error)?,
        _ => false,
    };
    Ok(molten_core::world_head::WorldHeadSignerObservation {
        key_identity_ref,
        role,
        authenticated: cryptographic.verified,
        current: is_current,
        revoked: is_revoked,
        authority_admitted: is_authority_admitted,
    })
}

pub(super) fn statement_set_ref(
    statements: &[(artifact_auth_core::ArtifactStatement, molten_core::world_head::WorldHeadStatementRef)],
) -> molten_node_host::error::Result<molten_core::world_head::WorldHeadStatementRef> {
    let mut refs = statements.iter().map(|(_, statement_ref)| statement_ref.as_str()).collect::<Vec<_>>();
    refs.sort_unstable();
    let mut hasher = blake3::Hasher::new_derive_key(STATEMENT_SET_IDENTITY_DOMAIN);
    let count = u64::try_from(refs.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("statement set count overflow"))?;
    hasher.update(&count.to_le_bytes());
    for reference in refs {
        let length = u64::try_from(reference.len())
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("statement ref length overflow"))?;
        hasher.update(&length.to_le_bytes());
        hasher.update(reference.as_bytes());
    }
    molten_core::world_head::WorldHeadStatementRef::new(format!("blake3:{}", hasher.finalize().to_hex())).map_err(
        |error| molten_node_host::error::Failure::invalid_harness(format!("statement set identity failed: {error}")),
    )
}

pub(super) struct TransitionReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) plan: Option<&'a molten_core::world_head::WorldHeadTransitionPlan>,
    pub(super) claim: &'a super::super::CanonicalWorldHeadClaim,
    pub(super) authentication: &'a WorldHeadAuthenticationResult,
    pub(super) authority_ref: &'a str,
    pub(super) issues: &'a [molten_core::world_head::WorldHeadIssue],
}

pub(super) fn transition_receipt(
    input: TransitionReceiptInput<'_>,
) -> molten_node_host::error::Result<super::super::CanonicalWorldHeadTransitionReceipt> {
    let TransitionReceiptInput {
        decision,
        plan,
        claim,
        authentication,
        authority_ref,
        issues,
    } = input;
    // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let issue_codes = issues.iter().map(molten_core::world_head::WorldHeadIssue::code).collect::<Vec<_>>();
    super::super::canonical_world_head_transition_receipt(&super::super::WorldHeadTransitionReceiptInput {
        decision,
        plan,
        claim_ref: &claim.claim_ref,
        statement_ref: &authentication.statement_ref,
        authentication_decision_ref: authentication.observation.decision_ref.as_str(),
        authority_ref,
        issue_codes: &issue_codes,
    })
}

pub(super) fn decision_issues(
    decision: molten_core::world_head::WorldHeadDecision,
) -> Vec<molten_core::world_head::WorldHeadIssue> {
    match decision {
        molten_core::world_head::WorldHeadDecision::Denied(issues) => issues,
        molten_core::world_head::WorldHeadDecision::Conflict(_) => {
            vec![molten_core::world_head::WorldHeadIssue::ConflictStateMismatch]
        }
        molten_core::world_head::WorldHeadDecision::Admitted(_) => Vec::new(),
    }
}

pub(super) fn port_error(error: super::super::WorldHeadPortError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world-head port failed: {error}"))
}

pub fn conflict_receipt(
    claim: &super::super::CanonicalWorldHeadClaim,
    authentication: &WorldHeadAuthenticationResult,
    authority_ref: &str,
    conflict: &molten_core::world_head::WorldHeadConflictSet,
) -> molten_node_host::error::Result<super::super::CanonicalWorldHeadTransitionReceipt> {
    let issue_codes = vec![format!("conflict:{}", conflict.conflict_ref)];
    super::super::canonical_world_head_transition_receipt(&super::super::WorldHeadTransitionReceiptInput {
        decision: DECISION_CONFLICT,
        plan: None,
        claim_ref: &claim.claim_ref,
        statement_ref: &authentication.statement_ref,
        authentication_decision_ref: authentication.observation.decision_ref.as_str(),
        authority_ref,
        issue_codes: &issue_codes,
    })
}

use super::*;

#[derive(Debug, Clone)]
pub struct TipExecutionRequest {
    pub claim: molten_core::world_head::TipClaim,
    pub history: Vec<molten_core::world_head::TipCommitHistoryNode>,
    pub policy: molten_core::world_head::TipPolicy,
    pub authentication_policy: artifact_auth_core::AuthenticationPolicy,
    pub signatures: Vec<super::super::TipSignatureCarrier>,
    pub currentness: molten_core::world_head::TipCurrentnessObservation,
    pub bounds: molten_core::world_head::TipBounds,
}

#[derive(Debug, Clone)]
pub struct TipAuthenticationResult {
    pub observation: molten_core::world_head::TipAuthenticationObservation,
    pub statement_ref: molten_core::world_head::WorldHeadStatementRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TipExecutionStatus {
    Applied,
    AlreadyApplied,
    Denied,
    Stale,
    Uncertain,
}

impl TipExecutionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::AlreadyApplied => "already-applied",
            Self::Denied => "denied",
            Self::Stale => "stale",
            Self::Uncertain => "uncertain",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TipExecutionResult {
    pub status: TipExecutionStatus,
    pub plan: Option<molten_core::world_head::TipTransitionPlan>,
    pub issues: Vec<molten_core::world_head::TipError>,
    pub receipt: super::super::CanonicalTipTransitionReceipt,
}

pub fn sign_tip_claim<S: WorldHeadSigningPort>(
    signer: &mut S,
    claim: &molten_core::world_head::TipClaim,
    role: molten_core::world_head::TipSignerRole,
) -> molten_node_host::error::Result<(
    super::super::CanonicalTipClaim,
    super::super::TipSignatureCarrier,
    molten_core::world_head::WorldHeadStatementRef,
)> {
    let canonical = super::super::canonical_tip_claim(claim)?;
    let identity = signer.signer_identity(role, &claim.policy_ref).map_err(port_error)?;
    let (statement, statement_ref) =
        super::super::tip_artifact_statement(&canonical, super::super::TipArtifactAuthInput {
            producer_id: &identity.producer_id,
            key_id: &identity.key_id,
            key_identity: identity.key_identity,
        })?;
    let signature = signer.sign_statement(&statement, role, &claim.policy_ref).map_err(port_error)?;
    Ok((canonical, signature, statement_ref))
}

/// Verifies detached carriers and derives every signer's role and authority.
///
/// A signer's role comes from the trusted policy key that its signed statement names, and its
/// authority comes from `signer_authority`; neither is taken from the unsigned carrier.
// r[impl molten.world_commit.world_head_truthful_receipts_and_verified_signers]
pub fn evaluate_tip_authentication<P: WorldHeadSignerAuthorityPort + ?Sized>(
    claim: &super::super::CanonicalTipClaim,
    policy: &artifact_auth_core::AuthenticationPolicy,
    carriers: &[super::super::TipSignatureCarrier],
    signer_authority: &mut P,
) -> molten_node_host::error::Result<TipAuthenticationResult> {
    let scope = super::super::tip_authentication_scope(claim)?;
    let statements = carriers
        .iter()
        .map(|carrier| {
            let key_identity = artifact_auth_ed25519::public_key_identity(&carrier.public_key_bytes);
            super::super::tip_artifact_statement(claim, super::super::TipArtifactAuthInput {
                producer_id: &carrier.producer_id,
                key_id: &carrier.key_id,
                key_identity,
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let evidence = statements
        .iter()
        .zip(carriers)
        .map(|((statement, _), carrier)| artifact_auth_ed25519::Ed25519Evidence {
            statement,
            generation: carrier.key_generation,
            public_key_bytes: &carrier.public_key_bytes,
            signature_bytes: &carrier.signature_bytes,
        })
        .collect::<Vec<_>>();
    let decision = artifact_auth_ed25519::verify_and_evaluate(policy, &scope, &evidence);
    let signers = statements
        .iter()
        .zip(carriers)
        .map(|((statement, _), carrier)| {
            signer_observation(
                SignerObservationInput {
                    policy,
                    claim: &claim.claim,
                    statement,
                    carrier,
                },
                &mut *signer_authority,
            )
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let statement_ref = statement_set_ref(&statements)?;
    let decision_ref = molten_core::world_head::WorldHeadAuthenticationDecisionRef::new(format!(
        "blake3:{}",
        decision.decision_blake3
    ))
    .map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid authentication decision ref: {error}"))
    })?;
    let is_policy_matches = policy.profile_id == scope.profile_id
        && scope.verifier_context.digest_hex
            == molten_preserves_shell::content_ref_hex(claim.claim.policy_ref.as_str())?;
    debug_assert_eq!(statements.len(), carriers.len());
    debug_assert_eq!(signers.len(), carriers.len());
    Ok(TipAuthenticationResult {
        observation: molten_core::world_head::TipAuthenticationObservation {
            statement_ref: statement_ref.clone(),
            decision_ref,
            passed: decision.passed,
            purpose_matches: scope.purpose == molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PURPOSE,
            policy_matches: is_policy_matches,
            signers,
        },
        statement_ref,
    })
}

pub fn apply_tip_transition<S, A>(
    store: &mut S,
    authority: &mut A,
    request: &TipExecutionRequest,
) -> molten_node_host::error::Result<TipExecutionResult>
where
    S: WorldHeadStatePort + WorldHeadReconciliationPort,
    A: WorldHeadAuthorityPort,
{
    let canonical = super::super::canonical_tip_claim(&request.claim)?;
    let current = store.read_head(&request.claim.branch_id).map_err(port_error)?;
    let authentication =
        evaluate_tip_authentication(&canonical, &request.authentication_policy, &request.signatures, authority)?;
    let authority_observation = authority
        .observe_authority(&request.claim.branch_id, &request.claim.policy_ref, request.claim.expected_generation)
        .map_err(port_error)?;
    let plan_request = molten_core::world_head::TipPlanRequest {
        claim_ref: canonical.claim_ref.clone(),
        claim: request.claim.clone(),
        current,
        history: request.history.clone(),
        policy: request.policy.clone(),
        authentication: authentication.observation.clone(),
        authority: authority_observation.clone(),
        currentness: request.currentness.clone(),
        bounds: request.bounds.clone(),
    };
    let decision = molten_core::world_head::plan_tip_transition(&plan_request);
    let molten_core::world_head::TipDecision::Admitted(plan) = decision else {
        return denied_execution(decision, &canonical, &authentication, authority_observation.authority_ref.as_str());
    };
    let receipt_context = OutcomeReceiptContext {
        plan: &plan,
        claim: &canonical,
        authentication: &authentication,
        authority_ref: authority_observation.authority_ref.as_str(),
    };
    // The store persists this receipt only inside the transaction that commits the successor
    // head, so a durable `applied` receipt is never written for a stale or failed mutation.
    // r[impl molten.world_commit.world_head_truthful_receipts_and_verified_signers]
    let applied_receipt = receipt_context.receipt(TipExecutionStatus::Applied, &[])?;
    let fresh_input = FreshRecheckInput {
        plan: &plan,
        plan_request: &plan_request,
        canonical: &canonical,
        authentication_policy: &request.authentication_policy,
        signatures: &request.signatures,
    };
    let mutation = store
        .apply_transition(&plan, &applied_receipt, |observed| recheck_fresh(&fresh_input, &mut *authority, observed))
        .map_err(port_error)?;
    // The returned receipt reflects the observed CAS outcome, never the pre-mutation admission.
    let (status, issues) = mutation_status(mutation);
    let receipt = if status == TipExecutionStatus::Applied {
        applied_receipt
    } else {
        receipt_context.receipt(status, &issues)?
    };
    if status == TipExecutionStatus::Uncertain {
        store.record_uncertain_transition(&plan, &receipt).map_err(port_error)?;
    }
    debug_assert!(!receipt.bytes.is_empty());
    debug_assert_eq!(plan.after.branch_id, request.claim.branch_id);
    Ok(TipExecutionResult {
        status,
        plan: Some(plan),
        issues,
        receipt,
    })
}

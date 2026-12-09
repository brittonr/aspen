//! The control-plane commit intent of a coordination mutation and its proposal to the control
//! registry.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::registry::CommandScreen;

const COORDINATION_COMMIT_INTENT_SCHEMA: &str = "molten.coordination.commit-intent.v1";

/// What the control plane commits for a coordination mutation: the request, the before-state, the
/// prepared after-state without token-claimed entries, and the token claims. The committed state is
/// that unbound state plus each claimed entry carrying a fencing token bound to the resulting
/// commit receipt.
pub(super) struct CommitIntent {
    pub(super) intent_ref: String,
    pub(super) value: molten_preserves_core::model::PackedValue,
    pub(super) unbound_snapshot: crate::snapshot::CoordinationStateSnapshot,
}

/// The fields a commit intent binds.
#[derive(Debug, Clone, Copy)]
pub struct CommitIntentValueInput<'a> {
    pub request_ref: &'a str,
    pub before_state_ref: &'a str,
    pub unbound_after_state_ref: &'a str,
    pub token_claim: Option<&'a crate::state::CoordinationTokenClaim>,
    pub time_sample: &'a crate::time::CoordinationTimeSample,
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The control-plane commit target of a coordination mutation. It names no fencing-token ref:
/// tokens bind the commit receipt of this intent, so the committed state is derived from the intent
/// and that receipt. It records the clock sample the mutation was evaluated at, so replay is
/// deterministic.
pub fn coordination_commit_intent_value(
    input: CommitIntentValueInput<'_>,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    crate::refs::validate_ref(input.request_ref, "coordination commit intent request ref")?;
    crate::refs::validate_ref(input.before_state_ref, "coordination commit intent before state ref")?;
    crate::refs::validate_ref(input.unbound_after_state_ref, "coordination commit intent unbound after state ref")?;
    crate::refs::validate_ref(&input.time_sample.time_basis_ref, "coordination commit intent time basis ref")?;
    let claims = input.token_claim.map_or_else(Vec::new, |claim| vec![token_claim_value(claim)]);
    let time = &input.time_sample;
    Ok(molten_preserves_core::build::record("coordination-commit-intent-v1", vec![
        molten_preserves_core::build::string(COORDINATION_COMMIT_INTENT_SCHEMA),
        molten_preserves_core::build::record("request", vec![molten_preserves_core::build::string(input.request_ref)]),
        molten_preserves_core::build::record("before-state", vec![molten_preserves_core::build::string(
            input.before_state_ref,
        )]),
        molten_preserves_core::build::record("unbound-after-state", vec![molten_preserves_core::build::string(
            input.unbound_after_state_ref,
        )]),
        molten_preserves_core::build::record("token-claims", vec![molten_preserves_core::build::sequence(claims)]),
        molten_preserves_core::build::record("time", vec![
            molten_preserves_core::build::string(&time.time_basis_ref),
            molten_preserves_core::build::u64_value(time.ticks),
        ]),
        crate::values::checks_value(&[
            ("commit-intent-bound", "pass"),
            ("token-bound-after-commit", "pass"),
            ("shell-clock-sampled", "pass"),
        ]),
    ]))
}

fn token_claim_value(claim: &crate::state::CoordinationTokenClaim) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("token-claim", vec![
        molten_preserves_core::build::string(&claim.service),
        molten_preserves_core::build::string(&claim.key),
        molten_preserves_core::build::string(&claim.owner),
        molten_preserves_core::build::u64_value(claim.token),
        molten_preserves_core::build::u64_value(claim.lease_epoch),
        molten_preserves_core::build::u64_value(claim.lease_expires_at),
    ])
}

pub(super) fn commit_intent_for(
    request: &crate::request::CoordinationRequest,
    before_snapshot: &crate::snapshot::CoordinationStateSnapshot,
    transition: &crate::primitive::PrimitiveTransitionResult,
) -> crate::error::Result<CommitIntent> {
    let time_sample = transition
        .time_sample
        .as_ref()
        .ok_or(crate::error::CoordinationError::Denied("passing coordination transition carries no clock sample"))?;
    let unbound_snapshot = crate::snapshot::snapshot_from_state(&transition.after_state)?;
    let value = coordination_commit_intent_value(CommitIntentValueInput {
        request_ref: &request.request_ref,
        before_state_ref: &before_snapshot.state_ref,
        unbound_after_state_ref: &unbound_snapshot.state_ref,
        token_claim: transition.token_claim.as_ref(),
        time_sample,
    })?;
    Ok(CommitIntent {
        intent_ref: crate::values::canonical_hash(&value),
        value,
        unbound_snapshot,
    })
}

/// Proposes `set-coordination-state` for the request's key, targeting the intent, through the
/// registry.
pub(super) fn propose_change<C>(
    runtime: &mut crate::runtime::CoordinationRuntime<C>,
    request: &crate::request::CoordinationRequest,
    intent: &CommitIntent,
    screen: &dyn CommandScreen,
) -> crate::error::Result<crate::registry::ControlRegistryProposal> {
    let command = crate::registry::control_registry_command_value(&crate::registry::ControlRegistryCommandInput {
        operation: "set-coordination-state".to_owned(),
        namespace: crate::status::coordination_namespace(&request.service),
        name: request.key.clone(),
        target_ref: Some(intent.intent_ref.clone()),
    })?;
    let evidence_refs = vec![
        request.request_ref.clone(),
        request.operation_id_ref.clone(),
        intent.intent_ref.clone(),
    ];
    let envelope = crate::registry::raft_command_envelope_value(&crate::registry::RaftCommandEnvelopeInput {
        group_ref: runtime.raft.manifest.manifest_ref.clone(),
        client_session: request.client_session.clone(),
        sequence: runtime.next_sequence,
        command,
        authority_refs: request.authority_refs.clone(),
        policy_refs: request.policy_refs.clone(),
        resource_refs: request.resource_refs.clone(),
        evidence_refs,
    })?;
    Ok(crate::registry::propose_control_registry_command(&mut runtime.raft, &envelope, screen)?)
}

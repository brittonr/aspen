//! Pure primitive transition cores: each admitted mutation evaluated against committed state at one
//! clock sample, producing the after-state, an optional fencing-token claim, and the status fact it
//! reflects.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod body;
mod counters;
mod membership;
mod mutex;

pub const SHELL_INTENT_COMMIT: &str = "control-plane-commit";
pub const SHELL_INTENT_ASSERT_STATUS: &str = "dataspace-status-assertion";
pub const SHELL_INTENT_EMIT_RECEIPT: &str = "emit-coordination-receipt";
pub const SHELL_INTENT_REPLAY_OUTPUT: &str = "return-prior-output";

// r[impl molten.coordination_state_machine_proof.primitive_transition_cores]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimitiveTransitionResult {
    pub kind: String,
    pub decision: String,
    pub before_state: crate::committed::ControlState,
    /// For a passing transition that grants a fencing token, `after_state` omits the claimed lock
    /// or election entry: the commit shell inserts it with the token bound to the control-plane
    /// commit receipt.
    pub after_state: crate::committed::ControlState,
    pub token_claim: Option<crate::committed::ControlTokenClaim>,
    /// The coordination clock sample a passing transition was evaluated at and commits.
    pub time_sample: Option<crate::chronology::ControlTimeSample>,
    pub status_fact: molten_preserves_core::model::PackedValue,
    pub output_facts: Vec<molten_preserves_core::model::PackedValue>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<(&'static str, &'static str)>,
    pub shell_intents: Vec<String>,
}

/// The committed state and manifest a transition core reads.
#[derive(Debug, Clone, Copy)]
pub struct Committed<'a> {
    pub state: &'a crate::committed::ControlState,
    pub manifest: &'a crate::charter::ControlServiceManifest,
}

#[derive(Debug, Clone)]
pub(crate) struct PreparedMutation {
    pub(crate) state: crate::committed::ControlState,
    pub(crate) token_claim: Option<crate::committed::ControlTokenClaim>,
    pub(crate) status_fact: molten_preserves_core::model::PackedValue,
    pub(crate) checks: Vec<(&'static str, &'static str)>,
}

impl PreparedMutation {
    pub(crate) fn untokened(
        state: crate::committed::ControlState,
        status_fact: molten_preserves_core::model::PackedValue,
        checks: &[(&'static str, &'static str)],
    ) -> Self {
        Self {
            state,
            token_claim: None,
            status_fact,
            checks: checks.to_vec(),
        }
    }
}

// r[impl molten.coordination_state_machine_proof.primitive_transition_cores]
/// Pure transition core: evaluates `request` at the shell's clock `sample`, which must come from
/// the committed time basis and may not regress. A passing transition records the sample as
/// committed time; a refused one preserves the state and carries the refusal as its diagnostic.
pub fn primitive_transition(
    committed: Committed<'_>,
    request: &crate::petition::ControlRequest,
    sample: &crate::chronology::ControlTimeSample,
) -> crate::denial::Result<PrimitiveTransitionResult> {
    let prepared = crate::chronology::admit_time_sample(committed.state, sample)
        .and_then(|now| prepare_mutation(committed, request, now));
    let mut prepared = match prepared {
        Ok(prepared) => prepared,
        Err(error) => return primitive_denial_transition(committed, request, vec![error.failure_text()]),
    };
    prepared.state.time_ticks = sample.ticks;
    debug_assert!(prepared.state.time_ticks >= committed.state.time_ticks);
    debug_assert!(!prepared.checks.is_empty());
    Ok(PrimitiveTransitionResult {
        kind: crate::voucher::TRANSITION_KIND_ADVANCE.to_owned(),
        decision: "pass".to_owned(),
        before_state: committed.state.clone(),
        after_state: prepared.state,
        token_claim: prepared.token_claim,
        time_sample: Some(sample.clone()),
        status_fact: prepared.status_fact.clone(),
        output_facts: vec![prepared.status_fact],
        diagnostics: Vec::new(),
        checks: prepared.checks,
        shell_intents: vec![SHELL_INTENT_COMMIT.to_owned(), SHELL_INTENT_ASSERT_STATUS.to_owned()],
    })
}

/// A refusal that preserves committed state and reports the current status of the requested key.
pub fn primitive_denial_transition(
    committed: Committed<'_>,
    request: &crate::petition::ControlRequest,
    diagnostics: Vec<String>,
) -> crate::denial::Result<PrimitiveTransitionResult> {
    let status_fact =
        crate::gatekeeping::status_fact_for(committed.state, committed.manifest, crate::gatekeeping::ServiceKey {
            service: &request.service,
            key: &request.key,
        })?;
    debug_assert!(!request.service.is_empty());
    debug_assert!(!request.key.is_empty());
    Ok(PrimitiveTransitionResult {
        kind: crate::voucher::TRANSITION_KIND_DENY_PRESERVE.to_owned(),
        decision: "deny".to_owned(),
        before_state: committed.state.clone(),
        after_state: committed.state.clone(),
        token_claim: None,
        time_sample: None,
        status_fact: status_fact.clone(),
        output_facts: vec![status_fact],
        diagnostics,
        checks: vec![("semantic-preserved-state", "pass")],
        shell_intents: vec![SHELL_INTENT_EMIT_RECEIPT.to_owned()],
    })
}

fn prepare_mutation(
    committed: Committed<'_>,
    request: &crate::petition::ControlRequest,
    now: u64,
) -> crate::denial::Result<PreparedMutation> {
    // Qualified paths keep every arm a constant pattern.
    match (request.service.as_str(), request.operation.as_str()) {
        (crate::vocab::SERVICE_LOCK, crate::vocab::OP_ACQUIRE) => mutex::prepare_lock_acquire(committed, request, now),
        (crate::vocab::SERVICE_LOCK, crate::vocab::OP_RELEASE) => mutex::prepare_lock_release(committed, request),
        (crate::vocab::SERVICE_LOCK | crate::vocab::SERVICE_ELECTION, crate::vocab::OP_EXPIRE) => {
            mutex::prepare_lease_expiry(committed, request, now)
        }
        (crate::vocab::SERVICE_QUEUE, crate::vocab::OP_ENQUEUE) => counters::prepare_queue_enqueue(committed, request),
        (crate::vocab::SERVICE_QUEUE, crate::vocab::OP_DEQUEUE) => counters::prepare_queue_dequeue(committed, request),
        (crate::vocab::SERVICE_SEMAPHORE, crate::vocab::OP_ACQUIRE) => {
            counters::prepare_semaphore_acquire(committed, request)
        }
        (crate::vocab::SERVICE_SEMAPHORE, crate::vocab::OP_RELEASE) => {
            counters::prepare_semaphore_release(committed, request)
        }
        (crate::vocab::SERVICE_RATE_LIMIT, crate::vocab::OP_ACQUIRE) => {
            counters::prepare_rate_acquire(committed, request)
        }
        (crate::vocab::SERVICE_ELECTION, crate::vocab::OP_ELECT) => {
            membership::prepare_election(committed, request, now)
        }
        (crate::vocab::SERVICE_ELECTION, crate::vocab::OP_RESIGN) => {
            membership::prepare_election_resign(committed, request)
        }
        (crate::vocab::SERVICE_BARRIER, crate::vocab::OP_ARRIVE) => membership::prepare_barrier(committed, request),
        (crate::vocab::SERVICE_REGISTRY, crate::vocab::OP_REGISTER) => {
            membership::prepare_registry_register(committed, request)
        }
        (crate::vocab::SERVICE_REGISTRY, crate::vocab::OP_UNREGISTER) => {
            membership::prepare_registry_unregister(committed, request)
        }
        _ => Err(crate::denial::ControlError::Denied("unsupported coordination mutation")),
    }
}

pub(crate) struct FencingTokenGrant<'a> {
    pub(crate) service: &'a str,
    pub(crate) owner: &'a str,
    pub(crate) lease_expires_at: u64,
}

/// Advances the fencing-token counter for a token-granting transition.
pub(crate) fn claim_fencing_token(
    committed: Committed<'_>,
    request: &crate::petition::ControlRequest,
    grant: FencingTokenGrant<'_>,
) -> crate::denial::Result<(crate::committed::ControlState, crate::committed::ControlTokenClaim)> {
    let token_number = committed.state.next_fencing_token;
    let mut state = committed.state.clone();
    state.next_fencing_token = token_number
        .checked_add(1)
        .ok_or(crate::denial::ControlError::Denied("coordination fencing token overflow"))?;
    let claim = crate::committed::ControlTokenClaim {
        service: grant.service.to_owned(),
        key: request.key.clone(),
        owner: grant.owner.to_owned(),
        token: token_number,
        lease_epoch: token_number,
        lease_expires_at: grant.lease_expires_at,
    };
    Ok((state, claim))
}

pub(crate) fn len_u64(count: usize, label: &'static str) -> crate::denial::Result<u64> {
    u64::try_from(count).map_err(|_| crate::denial::ControlError::Denied(label))
}

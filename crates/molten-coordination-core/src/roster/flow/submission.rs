//! Proposals: admitting an envelope's command, deduplicating client sequences, and the pure
//! transition the in-process registry commits.

/// Classifies a command that is not a control-registry command.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub trait CommandScreen {
    /// True when the command carries a non-control-plane payload (actor/protocol/gossip/...
    /// traffic).
    fn carries_non_control_plane_payload(&self, command: &molten_preserves_core::model::PackedValue) -> bool;
}

/// A prior use of an envelope's client sequence.
#[octet::sealed_enum]
enum DuplicateSequence {
    /// The same envelope again: its prior receipt is replayed.
    Replay(super::types::ControlRegistryReceipt),
    /// Another envelope, or an older sequence of the session: denied, naming the prior command.
    Conflict(super::ClientSessionRecord),
}

pub fn propose_control_registry_command(
    runtime: &mut super::types::ControlRegistryRuntime,
    envelope_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> super::denial::Result<super::types::ControlRegistryProposal> {
    let transition = propose_control_registry_transition_kernel(runtime, envelope_value, screen)?;
    apply_control_registry_transition(runtime, &transition);
    Ok(transition.proposal)
}

// r[impl molten.consensus_engine_traits.pure_transition_core]
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]
pub fn propose_control_registry_transition_kernel(
    runtime: &super::types::ControlRegistryRuntime,
    envelope_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> super::denial::Result<super::types::ControlRegistryTransition> {
    let envelope = super::directive::parse_raft_command_envelope(envelope_value)?;
    let (command, diagnostics) = admitted_command(&envelope.command, screen);
    if let Some(duplicate) = duplicate_sequence(runtime, &envelope) {
        let proposal = duplicate_proposal(runtime, envelope, duplicate, command.as_ref())?;
        return Ok(denied_transition(runtime, proposal));
    }
    let admission = proposal_diagnostics(runtime, &envelope, command.as_ref(), diagnostics)?;
    if !admission.is_empty() {
        let proposal = admission_denial(runtime, envelope, command.as_ref(), &admission)?;
        return Ok(denied_transition(runtime, proposal));
    }
    let command =
        command.ok_or(super::denial::RegistryError::Denied("missing admitted command after admission pass"))?;
    pass_transition(runtime, envelope, &command)
}

fn pass_transition(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: super::types::RaftCommandEnvelope,
    command: &super::types::ControlRegistryCommand,
) -> super::denial::Result<super::types::ControlRegistryTransition> {
    let draft = super::finality::pass_draft(runtime, &envelope)?;
    let (state_after, registry_receipt) =
        super::finality::apply_admitted_command_kernel(&runtime.state, &envelope, command, &draft.log_entry)?;
    let next_last_log_ref = Some(draft.log_entry.entry_ref.clone());
    debug_assert_eq!(draft.next_index, runtime.committed_index.saturating_add(1));
    debug_assert_eq!(registry_receipt.decision, "pass");
    Ok(super::types::ControlRegistryTransition {
        proposal: super::types::ControlRegistryProposal {
            decision: "pass".to_owned(),
            duplicate: false,
            envelope,
            predicates: vec![
                draft.append_predicate,
                draft.commit_predicate,
                draft.advancement_predicate,
            ],
            log_entry: Some(draft.log_entry),
            commit_receipt: draft.commit_receipt,
            registry_receipt,
        },
        state_after: Some(state_after),
        next_committed_index: draft.next_index,
        next_last_log_ref,
    })
}

fn admission_denial(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: super::types::RaftCommandEnvelope,
    command: Option<&super::types::ControlRegistryCommand>,
    admission: &[String],
) -> super::denial::Result<super::types::ControlRegistryProposal> {
    let commit_receipt = super::finality::deny_commit_receipt(runtime, &envelope, "proposal-deny", admission)?;
    let registry_receipt = super::finality::deny_registry_receipt(runtime, &envelope, command, admission)?;
    Ok(super::types::ControlRegistryProposal {
        decision: "deny".to_owned(),
        duplicate: false,
        envelope,
        predicates: Vec::new(),
        log_entry: None,
        commit_receipt,
        registry_receipt,
    })
}

/// A replayed duplicate returns its prior receipt; a conflicting duplicate is denied with the prior
/// command named.
fn duplicate_proposal(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: super::types::RaftCommandEnvelope,
    duplicate: DuplicateSequence,
    command: Option<&super::types::ControlRegistryCommand>,
) -> super::denial::Result<super::types::ControlRegistryProposal> {
    let (decision, diagnostics, registry_receipt) = match duplicate {
        DuplicateSequence::Replay(existing) => (existing.decision.clone(), Vec::new(), existing),
        DuplicateSequence::Conflict(session) => {
            let diagnostics = vec![format!(
                "conflicting duplicate client sequence {} for {}; prior command {}",
                envelope.sequence, envelope.client_session, session.result_command_ref
            )];
            let receipt = super::finality::deny_duplicate_registry_receipt(runtime, &envelope, command, &diagnostics)?;
            ("deny".to_owned(), diagnostics, receipt)
        }
    };
    let commit_receipt =
        super::finality::deny_commit_receipt(runtime, &envelope, "duplicate-client-sequence", &diagnostics)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    Ok(super::types::ControlRegistryProposal {
        decision,
        duplicate: true,
        envelope,
        predicates: Vec::new(),
        log_entry: None,
        commit_receipt,
        registry_receipt,
    })
}

// r[impl molten.consensus_engine_traits.imperative_shell]
pub(crate) fn apply_control_registry_transition(
    runtime: &mut super::types::ControlRegistryRuntime,
    transition: &super::types::ControlRegistryTransition,
) {
    if transition.proposal.decision != "pass" {
        return;
    }
    let Some(state_after) = transition.state_after.clone() else {
        return;
    };
    runtime.state = state_after;
    runtime.committed_index = transition.next_committed_index;
    runtime.last_log_ref.clone_from(&transition.next_last_log_ref);
    if let Some(log_entry) = &transition.proposal.log_entry {
        runtime.log_entries.push(log_entry.clone());
    }
    runtime.commit_receipts.push(transition.proposal.commit_receipt.clone());
    runtime.predicate_receipts.extend(transition.proposal.predicates.iter().cloned());
    runtime.registry_receipts.push(transition.proposal.registry_receipt.clone());
}

fn denied_transition(
    runtime: &super::types::ControlRegistryRuntime,
    proposal: super::types::ControlRegistryProposal,
) -> super::types::ControlRegistryTransition {
    super::types::ControlRegistryTransition {
        proposal,
        state_after: None,
        next_committed_index: runtime.committed_index,
        next_last_log_ref: runtime.last_log_ref.clone(),
    }
}

fn admitted_command(
    command: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> (Option<super::types::ControlRegistryCommand>, Vec<String>) {
    if let Ok(parsed) = super::directive::parse_control_registry_command(command) {
        return (Some(parsed), Vec::new());
    }
    let diagnostic = if screen.carries_non_control_plane_payload(command) {
        "non-control-plane payload rejected from Raft"
    } else {
        "unknown Raft command schema"
    };
    (None, vec![diagnostic.to_owned()])
}

fn proposal_diagnostics(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    command: Option<&super::types::ControlRegistryCommand>,
    mut diagnostics: Vec<String>,
) -> super::denial::Result<Vec<String>> {
    let missing = [
        (envelope.group_ref != runtime.manifest.manifest_ref, "command group does not match runtime manifest"),
        (envelope.authority_refs.is_empty(), "missing proposal authority evidence"),
        (envelope.policy_refs.is_empty(), "missing proposal policy evidence"),
        (envelope.resource_refs.is_empty(), "missing proposal resource evidence"),
        (envelope.evidence_refs.is_empty(), "missing proposal evidence"),
    ];
    diagnostics.extend(missing.iter().filter(|(is_missing, _)| *is_missing).map(|(_, text)| (*text).to_owned()));
    if let Some(command) = command {
        let schema = super::screening::operation_schema(&command.operation);
        if !runtime.manifest.command_schemas.iter().any(|value| value == schema) {
            diagnostics.push(format!("command schema {schema} is not admitted by manifest"));
        }
    }
    super::screening::validate_refs(&envelope.authority_refs, "proposal authority ref")?;
    super::screening::validate_refs(&envelope.policy_refs, "proposal policy ref")?;
    super::screening::validate_refs(&envelope.resource_refs, "proposal resource ref")?;
    super::screening::validate_refs(&envelope.evidence_refs, "proposal evidence ref")?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: super::MAX_RAFT_DIAGNOSTICS,
        },
        "raft proposal diagnostics",
    )?;
    debug_assert!(diagnostics.len() <= super::MAX_RAFT_DIAGNOSTICS);
    debug_assert!(!envelope.envelope_ref.is_empty());
    Ok(diagnostics)
}

fn duplicate_sequence(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
) -> Option<DuplicateSequence> {
    let sessions = &runtime.state.client_sessions;
    let is_same_client = |session: &&super::ClientSessionRecord| session.client_session == envelope.client_session;
    if let Some(session) = sessions.iter().filter(is_same_client).find(|session| session.sequence == envelope.sequence)
    {
        return Some(same_sequence_duplicate(runtime, envelope, session));
    }
    sessions
        .iter()
        .filter(is_same_client)
        .filter(|session| envelope.sequence <= session.sequence)
        .max_by_key(|session| session.sequence)
        .cloned()
        .map(DuplicateSequence::Conflict)
}

/// The envelope reuses a committed sequence: a replay when it is the same envelope with a receipt.
fn same_sequence_duplicate(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    session: &super::ClientSessionRecord,
) -> DuplicateSequence {
    if session.result_command_ref != envelope.envelope_ref {
        return DuplicateSequence::Conflict(session.clone());
    }
    runtime
        .registry_receipts
        .iter()
        .find(|receipt| receipt.command_ref == envelope.envelope_ref)
        .cloned()
        .map_or_else(|| DuplicateSequence::Conflict(session.clone()), DuplicateSequence::Replay)
}

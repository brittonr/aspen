//! Committing an admitted command: the next log entry with its append, local-commit and advancement
//! predicates, the state the command produces, and the receipts of a denial.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) struct PassDraft {
    pub(crate) next_index: u64,
    pub(crate) append_predicate: super::types::RaftPredicateReceipt,
    pub(crate) commit_predicate: super::types::RaftPredicateReceipt,
    pub(crate) advancement_predicate: super::types::RaftPredicateReceipt,
    pub(crate) log_entry: super::types::RaftLogEntry,
    pub(crate) commit_receipt: super::types::RaftCommitReceipt,
}

pub(crate) fn pass_draft(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
) -> super::denial::Result<PassDraft> {
    let next_index = runtime
        .committed_index
        .checked_add(1)
        .ok_or(super::denial::RegistryError::Denied("raft committed index overflow"))?;
    let append_checks = [
        (super::IN_PROCESS_REGISTRY_CHECK, "pass"),
        ("prior-log-binding", "pass"),
    ];
    let append_subjects = core::slice::from_ref(&envelope.envelope_ref);
    let append_predicate =
        pass_predicate("registry-append-consistency", runtime, next_index, append_subjects, &append_checks)?;
    let log_entry = super::decoding::parse_raft_log_entry(&super::receipts::raft_log_entry_value(
        &super::receipts::LogEntryValueInput {
            group_ref: &runtime.manifest.manifest_ref,
            term: runtime.term,
            index: next_index,
            prior_log_ref: runtime.last_log_ref.as_deref(),
            command_ref: &envelope.envelope_ref,
            command: &envelope.value,
            append_predicate_ref: &append_predicate.predicate_ref,
        },
    )?)?;
    // The registry is one process: a commit is a local apply of the next log index, not a quorum
    // decision.
    let commit_checks = [(super::IN_PROCESS_REGISTRY_CHECK, "pass"), ("log-entry-bound", "pass")];
    let commit_subjects = core::slice::from_ref(&log_entry.entry_ref);
    let commit_predicate =
        pass_predicate("registry-local-commit", runtime, next_index, commit_subjects, &commit_checks)?;
    let advancement_subjects = [runtime.state.state_ref.clone(), log_entry.entry_ref.clone()];
    let advancement_checks = [(super::IN_PROCESS_REGISTRY_CHECK, "pass"), ("monotonic-index", "pass")];
    let advancement_predicate =
        pass_predicate("registry-commit-advancement", runtime, next_index, &advancement_subjects, &advancement_checks)?;
    let commit_receipt = pass_commit(runtime, envelope, &log_entry, &append_predicate, &commit_predicate)?;
    debug_assert_eq!(next_index, runtime.committed_index.saturating_add(1));
    debug_assert_eq!(log_entry.index, next_index);
    Ok(PassDraft {
        next_index,
        append_predicate,
        commit_predicate,
        advancement_predicate,
        log_entry,
        commit_receipt,
    })
}

fn pass_predicate(
    predicate: &str,
    runtime: &super::types::ControlRegistryRuntime,
    index: u64,
    subjects: &[String],
    checks: &[(&str, &str)],
) -> super::denial::Result<super::types::RaftPredicateReceipt> {
    super::decoding::parse_predicate_receipt(&super::receipts::predicate_receipt_value(
        &super::receipts::PredicateReceiptInput {
            predicate,
            decision: "pass",
            group_ref: &runtime.manifest.manifest_ref,
            term: runtime.term,
            index,
            subjects,
            diagnostics: &[],
            checks,
        },
    )?)
}

fn pass_commit(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    log_entry: &super::types::RaftLogEntry,
    append_predicate: &super::types::RaftPredicateReceipt,
    commit_predicate: &super::types::RaftPredicateReceipt,
) -> super::denial::Result<super::types::RaftCommitReceipt> {
    super::decoding::parse_commit_receipt(&super::receipts::commit_receipt_value(
        &super::receipts::CommitReceiptValueInput {
            decision: "pass",
            group_ref: &runtime.manifest.manifest_ref,
            term: runtime.term,
            index: log_entry.index,
            command_ref: &envelope.envelope_ref,
            log_entry_ref: Some(&log_entry.entry_ref),
            append_predicate_ref: Some(&append_predicate.predicate_ref),
            commit_predicate_ref: Some(&commit_predicate.predicate_ref),
            diagnostics: &[],
        },
    )?)
}

pub(crate) fn apply_admitted_command_kernel(
    state_before: &super::types::ControlRegistryState,
    envelope: &super::types::RaftCommandEnvelope,
    command: &super::types::ControlRegistryCommand,
    log_entry: &super::types::RaftLogEntry,
) -> super::denial::Result<(super::types::ControlRegistryState, super::types::ControlRegistryReceipt)> {
    let mut maps = super::standing::state_maps(state_before)?;
    let key = super::ControlRegistryKey {
        namespace: command.namespace.clone(),
        name: command.name.clone(),
    };
    if command.operation == "remove" {
        maps.entries.remove(&key);
    } else {
        let target_ref = command
            .target_ref
            .clone()
            .ok_or(super::denial::RegistryError::Denied("admitted set command missing target ref"))?;
        maps.entries.insert(key, target_ref);
    }
    let session = super::ClientSessionRecord {
        client_session: envelope.client_session.clone(),
        sequence: envelope.sequence,
        result_command_ref: envelope.envelope_ref.clone(),
    };
    maps.sessions.insert(super::standing::ClientSequenceKey::of(&session), session);
    let state_after = super::standing::parse_control_registry_state(&super::standing::control_registry_state_value(
        super::standing::entries_from_map(&maps.entries),
        super::standing::sessions_from_map(&maps.sessions),
    )?)?;
    let receipt = super::decoding::parse_registry_receipt(&super::receipts::registry_receipt_value(
        &super::receipts::RegistryReceiptValueInput {
            decision: "pass",
            operation: &command.operation,
            command_ref: &envelope.envelope_ref,
            log_entry_ref: Some(&log_entry.entry_ref),
            state_before_ref: &state_before.state_ref,
            state_after_ref: Some(&state_after.state_ref),
            client_session: &envelope.client_session,
            sequence: envelope.sequence,
            duplicate: false,
            authority_refs: &envelope.authority_refs,
            policy_refs: &envelope.policy_refs,
            resource_refs: &envelope.resource_refs,
            diagnostics: &[],
        },
    )?)?;
    debug_assert!(!state_after.state_ref.is_empty());
    debug_assert_eq!(receipt.decision, "pass");
    Ok((state_after, receipt))
}

pub(crate) fn deny_commit_receipt(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    reason: &str,
    diagnostics: &[String],
) -> super::denial::Result<super::types::RaftCommitReceipt> {
    let mut all_diagnostics = Vec::with_capacity(diagnostics.len().saturating_add(1));
    all_diagnostics.push(reason.to_owned());
    all_diagnostics.extend(diagnostics.iter().cloned());
    super::decoding::parse_commit_receipt(&super::receipts::commit_receipt_value(
        &super::receipts::CommitReceiptValueInput {
            decision: "deny",
            group_ref: &runtime.manifest.manifest_ref,
            term: runtime.term,
            index: runtime.committed_index,
            command_ref: &envelope.envelope_ref,
            log_entry_ref: None,
            append_predicate_ref: None,
            commit_predicate_ref: None,
            diagnostics: &all_diagnostics,
        },
    )?)
}

pub(crate) fn deny_registry_receipt(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    command: Option<&super::types::ControlRegistryCommand>,
    diagnostics: &[String],
) -> super::denial::Result<super::types::ControlRegistryReceipt> {
    DeniedRegistryReceipt::new(runtime, envelope, command, diagnostics).build()
}

pub(crate) fn deny_duplicate_registry_receipt(
    runtime: &super::types::ControlRegistryRuntime,
    envelope: &super::types::RaftCommandEnvelope,
    command: Option<&super::types::ControlRegistryCommand>,
    diagnostics: &[String],
) -> super::denial::Result<super::types::ControlRegistryReceipt> {
    DeniedRegistryReceipt::new(runtime, envelope, command, diagnostics).duplicate().build()
}

struct DeniedRegistryReceipt<'a> {
    runtime: &'a super::types::ControlRegistryRuntime,
    envelope: &'a super::types::RaftCommandEnvelope,
    command: Option<&'a super::types::ControlRegistryCommand>,
    diagnostics: &'a [String],
    is_duplicate: bool,
}

impl<'a> DeniedRegistryReceipt<'a> {
    fn new(
        runtime: &'a super::types::ControlRegistryRuntime,
        envelope: &'a super::types::RaftCommandEnvelope,
        command: Option<&'a super::types::ControlRegistryCommand>,
        diagnostics: &'a [String],
    ) -> Self {
        Self {
            runtime,
            envelope,
            command,
            diagnostics,
            is_duplicate: false,
        }
    }

    fn duplicate(mut self) -> Self {
        self.is_duplicate = true;
        self
    }

    fn build(self) -> super::denial::Result<super::types::ControlRegistryReceipt> {
        super::decoding::parse_registry_receipt(&super::receipts::registry_receipt_value(
            &super::receipts::RegistryReceiptValueInput {
                decision: "deny",
                operation: self.command.map_or("deny", |value| value.operation.as_str()),
                command_ref: &self.envelope.envelope_ref,
                log_entry_ref: None,
                state_before_ref: &self.runtime.state.state_ref,
                state_after_ref: None,
                client_session: &self.envelope.client_session,
                sequence: self.envelope.sequence,
                duplicate: self.is_duplicate,
                authority_refs: &self.envelope.authority_refs,
                policy_refs: &self.envelope.policy_refs,
                resource_refs: &self.envelope.resource_refs,
                diagnostics: self.diagnostics,
            },
        )?)
    }
}

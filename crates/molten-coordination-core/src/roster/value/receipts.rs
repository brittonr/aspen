//! Encoders of the registry's log entries and commit, registry and predicate receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) struct PredicateReceiptInput<'a> {
    pub(crate) predicate: &'a str,
    pub(crate) decision: &'a str,
    pub(crate) group_ref: &'a str,
    pub(crate) term: u64,
    pub(crate) index: u64,
    pub(crate) subjects: &'a [String],
    pub(crate) diagnostics: &'a [String],
    pub(crate) checks: &'a [(&'a str, &'a str)],
}

pub(crate) struct LogEntryValueInput<'a> {
    pub(crate) group_ref: &'a str,
    pub(crate) term: u64,
    pub(crate) index: u64,
    pub(crate) prior_log_ref: Option<&'a str>,
    pub(crate) command_ref: &'a str,
    pub(crate) command: &'a molten_preserves_core::model::PackedValue,
    pub(crate) append_predicate_ref: &'a str,
}

pub(crate) struct CommitReceiptValueInput<'a> {
    pub(crate) decision: &'a str,
    pub(crate) group_ref: &'a str,
    pub(crate) term: u64,
    pub(crate) index: u64,
    pub(crate) command_ref: &'a str,
    pub(crate) log_entry_ref: Option<&'a str>,
    pub(crate) append_predicate_ref: Option<&'a str>,
    pub(crate) commit_predicate_ref: Option<&'a str>,
    pub(crate) diagnostics: &'a [String],
}

pub(crate) struct RegistryReceiptValueInput<'a> {
    pub(crate) decision: &'a str,
    pub(crate) operation: &'a str,
    pub(crate) command_ref: &'a str,
    pub(crate) log_entry_ref: Option<&'a str>,
    pub(crate) state_before_ref: &'a str,
    pub(crate) state_after_ref: Option<&'a str>,
    pub(crate) client_session: &'a str,
    pub(crate) sequence: u64,
    pub(crate) duplicate: bool,
    pub(crate) authority_refs: &'a [String],
    pub(crate) policy_refs: &'a [String],
    pub(crate) resource_refs: &'a [String],
    pub(crate) diagnostics: &'a [String],
}

pub(crate) fn raft_log_entry_value(
    input: &LogEntryValueInput<'_>,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::require_ref(input.group_ref, crate::roster::screening::RegistryLabel("raft log group ref"))?;
    super::screening::require_ref(input.command_ref, crate::roster::screening::RegistryLabel("raft log command ref"))?;
    super::screening::require_ref(
        input.append_predicate_ref,
        crate::roster::screening::RegistryLabel("raft log append predicate ref"),
    )?;
    super::screening::require_optional_ref(input.prior_log_ref, "raft log prior ref")?;
    debug_assert!(!input.group_ref.is_empty());
    debug_assert!(!input.command_ref.is_empty());
    Ok(molten_preserves_core::build::record("raft-log-entry-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_LOG_ENTRY_SCHEMA),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(input.group_ref)]),
        molten_preserves_core::build::record("term", vec![molten_preserves_core::build::u64_value(input.term)]),
        molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(input.index)]),
        molten_preserves_core::build::record("prior-log", vec![molten_preserves_core::build::optional_ref_value(
            input.prior_log_ref,
        )]),
        molten_preserves_core::build::record("command-ref", vec![molten_preserves_core::build::string(
            input.command_ref,
        )]),
        molten_preserves_core::build::record("command", vec![input.command.clone()]),
        molten_preserves_core::build::record("append-predicate", vec![molten_preserves_core::build::string(
            input.append_predicate_ref,
        )]),
        molten_preserves_core::build::checks_value(&[("append-consistency", "pass"), ("command-ref-binding", "pass")]),
    ]))
}

pub(crate) fn commit_receipt_value(
    input: &CommitReceiptValueInput<'_>,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::require_ref(input.group_ref, crate::roster::screening::RegistryLabel("raft commit group ref"))?;
    super::screening::require_ref(
        input.command_ref,
        crate::roster::screening::RegistryLabel("raft commit command ref"),
    )?;
    debug_assert!(!input.group_ref.is_empty());
    debug_assert!(!input.command_ref.is_empty());
    // v2 drops the v1 `quorum` member list and `quorum-commit` check: the in-process registry commits
    // without collecting acknowledgements from any member.
    Ok(molten_preserves_core::build::record("raft-commit-receipt-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_COMMIT_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(input.group_ref)]),
        molten_preserves_core::build::record("term", vec![molten_preserves_core::build::u64_value(input.term)]),
        molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(input.index)]),
        molten_preserves_core::build::record("command", vec![molten_preserves_core::build::string(input.command_ref)]),
        molten_preserves_core::build::record("log-entry", vec![molten_preserves_core::build::optional_ref_value(
            input.log_entry_ref,
        )]),
        molten_preserves_core::build::record("append-predicate", vec![
            molten_preserves_core::build::optional_ref_value(input.append_predicate_ref),
        ]),
        molten_preserves_core::build::record("commit-predicate", vec![
            molten_preserves_core::build::optional_ref_value(input.commit_predicate_ref),
        ]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            input.diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("registry-commit", input.decision),
            ("decision-before-apply", "pass"),
        ]),
    ]))
}

pub(crate) fn registry_receipt_value(
    input: &RegistryReceiptValueInput<'_>,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::require_ref(
        input.command_ref,
        crate::roster::screening::RegistryLabel("control registry command ref"),
    )?;
    super::screening::require_ref(
        input.state_before_ref,
        crate::roster::screening::RegistryLabel("control registry state-before ref"),
    )?;
    super::screening::require_optional_ref(input.state_after_ref, "control registry state-after ref")?;
    debug_assert!(!input.command_ref.is_empty());
    debug_assert!(!input.state_before_ref.is_empty());
    Ok(molten_preserves_core::build::record("control-registry-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::CONTROL_REGISTRY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(input.operation)]),
        molten_preserves_core::build::record("command", vec![molten_preserves_core::build::string(input.command_ref)]),
        molten_preserves_core::build::record("log-entry", vec![molten_preserves_core::build::optional_ref_value(
            input.log_entry_ref,
        )]),
        molten_preserves_core::build::record("state-before", vec![molten_preserves_core::build::string(
            input.state_before_ref,
        )]),
        molten_preserves_core::build::record("state-after", vec![molten_preserves_core::build::optional_ref_value(
            input.state_after_ref,
        )]),
        molten_preserves_core::build::record("client-session", vec![molten_preserves_core::build::string(
            input.client_session,
        )]),
        molten_preserves_core::build::record("sequence", vec![molten_preserves_core::build::u64_value(input.sequence)]),
        molten_preserves_core::build::record("duplicate", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(input.duplicate),
        )]),
        molten_preserves_core::build::record("authority", vec![molten_preserves_core::build::refs_sequence(
            input.authority_refs,
        )]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(
            input.policy_refs,
        )]),
        molten_preserves_core::build::record("resource", vec![molten_preserves_core::build::refs_sequence(
            input.resource_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            input.diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("deterministic-apply", input.decision),
            ("client-session-idempotency", "pass"),
        ]),
    ]))
}

pub(crate) fn predicate_receipt_value(
    input: &PredicateReceiptInput<'_>,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::validate_non_empty(input.predicate, crate::roster::screening::RegistryLabel("raft predicate"))?;
    super::screening::require_ref(
        input.group_ref,
        crate::roster::screening::RegistryLabel("raft predicate group ref"),
    )?;
    super::screening::validate_refs(input.subjects, "raft predicate subject ref")?;
    debug_assert!(!input.predicate.is_empty());
    debug_assert!(!input.group_ref.is_empty());
    Ok(molten_preserves_core::build::record("raft-predicate-receipt-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_PREDICATE_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("predicate", vec![molten_preserves_core::build::string(input.predicate)]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(input.group_ref)]),
        molten_preserves_core::build::record("term", vec![molten_preserves_core::build::u64_value(input.term)]),
        molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(input.index)]),
        molten_preserves_core::build::record("subjects", vec![molten_preserves_core::build::refs_sequence(
            input.subjects,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            input.diagnostics,
        )]),
        molten_preserves_core::build::checks_value(input.checks),
    ]))
}

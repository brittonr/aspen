//! Shared fixtures: deterministic refs, envelopes, command screens, and runtime marks.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::CommandScreen;

pub(super) const RAFT_DECISION_PASS: &str = "pass";
pub(super) const RAFT_DECISION_DENY: &str = "deny";
pub(super) const RAFT_TEST_INITIAL_SEQUENCE: u64 = 1;

/// Flags a command whose record label names non-control-plane traffic, as the shell's text screen
/// flags its rendering.
pub(super) struct LabelScreen;

const NON_CONTROL_PLANE_MARKERS: &[&str] = &["actor-message", "protocol-message", "gossip", "blob-transfer"];

impl CommandScreen for LabelScreen {
    fn carries_non_control_plane_payload(&self, command: &molten_preserves_core::model::PackedValue) -> bool {
        let molten_preserves_core::model::PackedValue::Record(record) = command else {
            return false;
        };
        let label = record.label.as_symbol().unwrap_or_default();
        NON_CONTROL_PLANE_MARKERS.iter().any(|marker| label.contains(marker))
    }
}

pub(super) fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("raft-control-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}

pub(super) fn auth() -> Vec<String> {
    vec![test_ref("authority")]
}

pub(super) fn resources() -> Vec<String> {
    vec![test_ref("resource")]
}

pub(super) fn fixture_runtime() -> crate::roster::ControlRegistryRuntime {
    crate::roster::run_control_registry_fixture(&LabelScreen).expect("run fixture")
}

pub(super) fn fresh_runtime() -> crate::roster::ControlRegistryRuntime {
    crate::roster::new_control_registry_runtime(
        &crate::roster::control_registry_fixture_manifest_value().expect("manifest"),
    )
    .expect("runtime")
}

pub(super) struct CommandSpec<'a> {
    pub(super) operation: &'a str,
    pub(super) namespace: &'a str,
    pub(super) name: &'a str,
    pub(super) target: Option<&'a str>,
}

pub(super) struct ReceiptIndexCommand<'a> {
    pub(super) name: &'a str,
    pub(super) target_label: &'a str,
}

pub(super) fn command_value(spec: CommandSpec<'_>) -> molten_preserves_core::model::PackedValue {
    crate::roster::control_registry_command_value(&crate::roster::ControlRegistryCommandInput {
        operation: spec.operation.to_owned(),
        namespace: spec.namespace.to_owned(),
        name: spec.name.to_owned(),
        target_ref: spec.target.map(test_ref),
    })
    .expect("command")
}

pub(super) fn command_for_receipt_index(spec: ReceiptIndexCommand<'_>) -> molten_preserves_core::model::PackedValue {
    command_value(CommandSpec {
        operation: "set-receipt-index",
        namespace: "receipt-index",
        name: spec.name,
        target: Some(spec.target_label),
    })
}

/// An envelope carrying `command` with authority, the manifest's policy and resources, and
/// evidence.
pub(super) fn envelope_for(
    runtime: &crate::roster::ControlRegistryRuntime,
    client_session: &str,
    sequence: u64,
    command: molten_preserves_core::model::PackedValue,
) -> molten_preserves_core::model::PackedValue {
    envelope_with_authority(runtime, client_session, sequence, command, auth())
}

pub(super) fn envelope_with_authority(
    runtime: &crate::roster::ControlRegistryRuntime,
    client_session: &str,
    sequence: u64,
    command: molten_preserves_core::model::PackedValue,
    authority_refs: Vec<String>,
) -> molten_preserves_core::model::PackedValue {
    crate::roster::raft_command_envelope_value(&crate::roster::RaftCommandEnvelopeInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        client_session: client_session.to_owned(),
        sequence,
        command,
        authority_refs,
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("raft command envelope")
}

/// `value`'s `label` record of `arity` fields rebuilt under `new_label` with `replacements`.
pub(super) fn relabel(
    value: &molten_preserves_core::model::PackedValue,
    labels: (&str, &str),
    arity: u64,
    replacements: &[(usize, molten_preserves_core::model::PackedValue)],
) -> molten_preserves_core::model::PackedValue {
    let mut fields = value.symbol_record_fields(labels.0, arity).expect("record fields").to_vec();
    for (index, replacement) in replacements {
        fields[*index] = replacement.clone();
    }
    molten_preserves_core::build::record(labels.1, fields)
}

/// The runtime state ref and log, commit, and registry receipt counts at one point of a test.
pub(super) struct RuntimeMark {
    state_ref: String,
    log_entries: usize,
    commit_receipts: usize,
    registry_receipts: usize,
}

impl RuntimeMark {
    pub(super) fn of(runtime: &crate::roster::ControlRegistryRuntime) -> Self {
        Self {
            state_ref: runtime.state.state_ref.clone(),
            log_entries: runtime.log_entries.len(),
            commit_receipts: runtime.commit_receipts.len(),
            registry_receipts: runtime.registry_receipts.len(),
        }
    }

    pub(super) fn assert_state_and_log_unchanged(&self, runtime: &crate::roster::ControlRegistryRuntime) {
        assert_eq!(runtime.state.state_ref, self.state_ref);
        assert_eq!(runtime.log_entries.len(), self.log_entries);
    }

    pub(super) fn assert_all_unchanged(&self, runtime: &crate::roster::ControlRegistryRuntime) {
        self.assert_state_and_log_unchanged(runtime);
        assert_eq!(runtime.commit_receipts.len(), self.commit_receipts);
        assert_eq!(runtime.registry_receipts.len(), self.registry_receipts);
    }
}

//! A child's observation of itself for publication: the base replica's state, log, and evidence
//! hashes, the fast-path service's status, and the wire's counts.

use super::super::*;

type Phase = molten_fastpath_core::succession::RecoveryPhase;
type Supervision = crate::fabric_consistency::fastpath::shell::OverseerPhase;

fn recovery_phase(phase: &Phase) -> String {
    match phase {
        Phase::Normal => "normal",
        Phase::Paused => "paused",
        Phase::Agreed => "agreed",
        Phase::MarkerCommitted => "marker-committed",
    }
    .to_owned()
}

fn supervision_phase(phase: Supervision) -> String {
    match phase {
        Supervision::Running => "running",
        Supervision::BackingOff { .. } => "backing-off",
        Supervision::Exhausted => "exhausted",
        Supervision::RolledBack => "rolled-back",
        Supervision::Draining { .. } => "draining",
        Supervision::Stopped => "stopped",
    }
    .to_owned()
}

impl super::super::turn::Replica {
    pub(in super::super) fn observe(&self) -> crate::failures::Result<super::state::NodeSnapshot> {
        let state = self.state();
        let marker_schema_ref = crate::fabric_consistency::fastpath::shell::marker_schema_ref()?;
        let log = state
            .log
            .iter()
            .map(|entry| super::state::LogEntry {
                index: entry.index,
                term: entry.term,
                kind: if entry.is_leader_noop() {
                    super::state::EntryKind::Noop
                } else if entry.command_schema_ref == marker_schema_ref {
                    super::state::EntryKind::Marker
                } else {
                    super::state::EntryKind::Command
                },
                request_ref: entry.request_ref.clone(),
                is_committed: entry.index <= state.commit_index,
            })
            .collect();
        let service = &self.parts.node.service;
        let record_refs = service.evidence().records().iter().map(|record| record.evidence_ref.as_str());
        let evidence_ref =
            crate::codec::canonical_hash(&crate::codec::record("fastpath-live-base-evidence-v1", vec![
                crate::codec::sequence(record_refs.map(crate::codec::string).collect()),
            ]))?;
        debug_assert!(!evidence_ref.is_empty());
        debug_assert!(!self.node_id.is_empty());
        Ok(super::state::NodeSnapshot {
            node_id: self.node_id.clone(),
            process_id: u64::from(std::process::id()),
            commands_done: self.commands_done,
            role: state.role,
            term: state.current_term,
            commit_index: state.commit_index,
            is_recovering: matches!(state.rejoin, ReplicaRejoin::Recovering(_)),
            log,
            shell: self.shell_state()?,
            wire: self.parts.wire.counts(),
            replies: self.replies.clone(),
            evidence_ref,
            health_ref: service.aggregate_health_evidence()?.evidence_ref,
        })
    }

    fn shell_state(&self) -> crate::failures::Result<super::state::ShellSnapshot> {
        let storage = self.parts.storage.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
        let has_table = crate::fabric_consistency::raft::FastViewTable::exists(&storage)?;
        let Some(shell) = self.parts.shell.as_ref() else {
            return Ok(super::state::ShellSnapshot {
                has_table,
                ..super::state::ShellSnapshot::default()
            });
        };
        let status = shell.service().status()?;
        let accepted = shell
            .service()
            .node()
            .map(|node| {
                node.accepted()
                    .iter()
                    .map(crate::fabric_consistency::fastpath::shell::request_ref)
                    .collect::<crate::failures::Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        debug_assert!(!status.node_id.is_empty());
        debug_assert!(!status.evidence_ref.is_empty());
        Ok(super::state::ShellSnapshot {
            is_active: status.is_active,
            inactive: status.inactive_reason.map(|reason| format!("{reason:?}")).unwrap_or_default(),
            supervision: supervision_phase(shell.phase()),
            view: status.acceleration_view,
            phase: status.recovery_phase.as_ref().map(recovery_phase).unwrap_or_default(),
            is_leading: status.is_leading,
            is_every_replica_required: status.is_every_replica_required,
            is_order_broken: status.is_order_promise_broken,
            fault: status.fault.map(|fault| format!("{fault:?}")).unwrap_or_default(),
            inflight: u64::try_from(status.inflight_attempts)
                .map_err(|_| crate::failures::Failure::invalid_harness("fast-path in-flight count exceeds its bound"))?,
            counters: status.counters,
            accepted,
            has_table,
        })
    }
}

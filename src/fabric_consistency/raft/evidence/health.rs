use super::*;

pub(super) fn aggregate(
    ledger: &ReplicaLedger,
    state: &ReplicaState,
    production_admitted: bool,
) -> crate::failures::Result<ReplicaAggregateHealth> {
    let has_diagnostic = ledger.diagnostic.is_some() || ledger.transport_diagnostic.is_some();
    let is_degraded = ledger.saturated || has_diagnostic || !state.pending_reads.is_empty();
    let status = if state.lifecycle == ReplicaLifecycle::Stopped {
        "stopped"
    } else if matches!(state.rejoin, ReplicaRejoin::Recovering(_)) {
        "recovering"
    } else if matches!(state.rejoin, ReplicaRejoin::VoteFenced { .. }) {
        "vote-fenced"
    } else if matches!(state.rejoin, ReplicaRejoin::Rebuilding(_)) {
        // r[impl molten.consensus.disk_loss_rebuild_entry]
        "rebuilding"
    } else if is_degraded {
        "degraded"
    } else {
        "healthy"
    };
    let selected_refs = crate::codec::sequence(
        ledger.records.iter().map(|record| crate::codec::string(&record.evidence_ref)).collect(),
    );
    let diagnostic = ledger.diagnostic.as_ref().or(ledger.transport_diagnostic.as_ref());
    let diagnostic_ref = diagnostic.map(|diagnostic| crate::codec::content_ref_from_bytes(diagnostic.as_bytes()));
    let diagnostic_value = diagnostic_ref.as_deref().map_or_else(
        || crate::codec::record("none", Vec::new()),
        |reference| crate::codec::record("some", vec![crate::codec::string(reference)]),
    );
    let evidence_ref =
        crate::codec::canonical_hash(&crate::codec::record("raft-aggregate-health-evidence-v1", vec![
            crate::codec::string(&ledger.group_binding_ref),
            crate::codec::u64_value(ledger.service_generation),
            crate::codec::string(&ledger.node_id),
            crate::codec::string(status),
            crate::codec::u64_value(state.current_term),
            crate::codec::u64_value(state.commit_index),
            crate::codec::u64_value(state.last_applied),
            crate::codec::u64_value(u64::try_from(ledger.records.len()).map_err(|_| {
                crate::failures::Failure::invalid_harness("live Raft evidence record count exceeds u64")
            })?),
            crate::codec::u64_value(ledger.suppressed_heartbeat_count),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(ledger.saturated)),
            diagnostic_value,
            selected_refs,
            crate::codec::bool_value(crate::codec::BooleanAtom::from(production_admitted)),
        ]))?;
    debug_assert!(!evidence_ref.is_empty());
    debug_assert!(!status.is_empty());
    Ok(ReplicaAggregateHealth {
        status: status.to_string(),
        selected_record_count: ledger.records.len(),
        suppressed_heartbeat_count: ledger.suppressed_heartbeat_count,
        saturated: ledger.saturated,
        diagnostic: diagnostic.cloned(),
        evidence_ref,
        production_admitted,
    })
}

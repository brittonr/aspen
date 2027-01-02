type Command = super::RaftCommand;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::RunFixture { out } => run_fixture(out),
        Command::MembershipPreflight { out, peer } => run_membership_preflight(out, &peer),
        Command::Show { artifact } => run_show(artifact),
    }
}

fn run_fixture(out: std::path::PathBuf) -> Outcome<()> {
    let runtime = molten::quorum::run_control_registry_fixture()?;
    let read = molten::quorum::read_control_registry(&molten::quorum::ControlRegistryReadInput {
        runtime: &runtime,
        read_consistency_mode: molten::quorum::READ_CONSISTENCY_LOCAL_COMMITTED.to_string(),
        namespace: "protocol".to_string(),
        name: "proto:request-response".to_string(),
        authority_refs: vec![crate::app::shared::io::synthetic_remote_ref("raft-read-authority")?],
        resource_refs: runtime.manifest.resource_refs.clone(),
    })?;
    let log_refs = runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()).collect::<Vec<_>>();
    let snapshot = molten::quorum::snapshot_control_registry(&molten::quorum::RaftSnapshotInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        term: runtime.term,
        index: runtime.committed_index,
        state: runtime.state.value.clone(),
        log_refs,
    })?;
    let recovery = molten::quorum::recover_control_registry(&molten::quorum::RaftRecoveryInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        snapshot: snapshot.value.clone(),
        log_entries: Vec::new(),
    })?;
    debug_assert!(!runtime.manifest.manifest_ref.is_empty(), "raft runtime manifest ref must be non-empty");
    debug_assert!(!runtime.state.state_ref.is_empty(), "raft runtime state ref must be non-empty");
    super::io::write_fixture(&out, &runtime, &read.value, &snapshot.value, &recovery.value)?;
    println!(
        "raft fixture committed={} entries={} state={} out={}",
        runtime.committed_index,
        runtime.state.entries.len(),
        runtime.state.state_ref,
        out.display()
    );
    Ok(())
}

fn run_membership_preflight(out: std::path::PathBuf, peer: &str) -> Outcome<()> {
    let evidence_ref = crate::app::shared::io::synthetic_remote_ref("membership-evidence")?;
    let request = molten::raft_membership_core::ChangeRequest {
        group_ref: crate::app::shared::io::synthetic_remote_ref("raft-group")?,
        target_peer_ref: crate::app::shared::io::synthetic_remote_ref(peer)?,
        target_session_ref: crate::app::shared::io::synthetic_remote_ref(&format!("session:{peer}"))?,
        requested_role: "voter".to_string(),
        configuration_ref: crate::app::shared::io::synthetic_remote_ref("configuration")?,
        peer_session_scope: "raft-membership".to_string(),
        authority_refs: vec![evidence_ref.clone()],
        policy_refs: vec![evidence_ref.clone()],
        resource_refs: vec![evidence_ref.clone()],
        source_gate_refs: vec![evidence_ref.clone()],
        provenance_refs: vec![evidence_ref.clone()],
        compatibility_refs: vec![evidence_ref.clone()],
        snapshot_refs: vec![evidence_ref.clone()],
        replay_refs: vec![evidence_ref.clone()],
        quorum_safety_refs: vec![evidence_ref.clone()],
        operator_evidence_refs: vec![evidence_ref],
    };
    let receipt = molten::raft_membership_core::preflight(&request)?;
    debug_assert!(!receipt.decision.is_empty(), "membership preflight decision must be non-empty");
    debug_assert!(!receipt.receipt_ref.is_empty(), "membership preflight receipt ref must be non-empty");
    std::fs::write(&out, molten::codec::to_text(&receipt.value)?)?;
    println!(
        "raft membership preflight peer={} decision={} receipt={} out={}",
        peer,
        receipt.decision,
        receipt.receipt_ref,
        out.display()
    );
    Ok(())
}

fn run_show(artifact: std::path::PathBuf) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    println!("{}", super::io::artifact_summary(&value)?);
    Ok(())
}

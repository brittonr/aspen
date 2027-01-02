//! Reads: committed-state binding, local-stale classification, and rejection of v1 receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
struct RegistryReadSpec<'a> {
    mode: &'a str,
    name: &'a str,
}

fn registry_read<'a>(
    runtime: &'a crate::roster::ControlRegistryRuntime,
    spec: RegistryReadSpec<'_>,
) -> crate::roster::ControlRegistryReadInput<'a> {
    crate::roster::ControlRegistryReadInput {
        runtime,
        read_consistency_mode: spec.mode.to_owned(),
        namespace: "protocol".to_owned(),
        name: spec.name.to_owned(),
        authority_refs: super::support::auth(),
        resource_refs: super::support::resources(),
    }
}

fn committed_read(runtime: &crate::roster::ControlRegistryRuntime, name: &str) -> crate::roster::RaftReadReceipt {
    crate::roster::read_control_registry(&registry_read(runtime, RegistryReadSpec {
        mode: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED,
        name,
    }))
    .expect("committed read")
}

fn read_receipt_check(read: &crate::roster::RaftReadReceipt, name: &str) -> String {
    let fields = read.value.symbol_record_fields("raft-read-receipt-v2", 15).expect("read receipt fields");
    crate::roster::columns::parse_checks(&fields[14])
        .expect("read checks")
        .into_iter()
        .find_map(|(check, status)| (check == name).then_some(status))
        .expect("read check present")
}

fn read_receipt_committed_index(read: &crate::roster::RaftReadReceipt) -> u64 {
    let fields = read.value.symbol_record_fields("raft-read-receipt-v2", 15).expect("read receipt fields");
    crate::roster::columns::record_u64(&fields[5], "committed-index").expect("committed index")
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn local_committed_read_binds_the_instance_committed_state() {
    // r[verify molten.consensus.read_consistency_modes]
    let mut runtime = super::support::fixture_runtime();
    let first = committed_read(&runtime, "proto:request-response");
    assert_eq!(first.decision, super::support::RAFT_DECISION_PASS);
    assert!(first.diagnostics.is_empty());
    assert_eq!(read_receipt_check(&first, "committed-state-bound"), super::support::RAFT_DECISION_PASS);
    assert_eq!(read_receipt_check(&first, "local-stale-non-authoritative"), "diagnostic");
    assert_eq!(read_receipt_committed_index(&first), runtime.committed_index);
    let first_fields = crate::roster::lookup::read_receipt_fields(&first.value).expect("first fields");
    assert_eq!(first_fields.state_ref, runtime.state.state_ref);
    assert_eq!(first_fields.group_ref, runtime.manifest.manifest_ref);
    assert!(first_fields.committed_read_predicate_ref.is_some());

    let command = super::support::command_for_receipt_index(super::support::ReceiptIndexCommand {
        name: "committed-read",
        target_label: "committed-read-target",
    });
    let envelope = super::support::envelope_for(
        &runtime,
        "client:committed-read",
        super::support::RAFT_TEST_INITIAL_SEQUENCE,
        command,
    );
    let proposal =
        crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
            .expect("proposal");
    assert_eq!(proposal.decision, super::support::RAFT_DECISION_PASS);
    let second = committed_read(&runtime, "proto:request-response");
    let second_fields = crate::roster::lookup::read_receipt_fields(&second.value).expect("second fields");
    assert_eq!(second.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(second_fields.state_ref, runtime.state.state_ref);
    assert_ne!(second_fields.state_ref, first_fields.state_ref);
    assert_eq!(read_receipt_committed_index(&second), read_receipt_committed_index(&first) + 1);
    assert_ne!(second_fields.committed_read_predicate_ref, first_fields.committed_read_predicate_ref);

    let missing = committed_read(&runtime, "proto:absent");
    assert_eq!(missing.decision, super::support::RAFT_DECISION_DENY);
    assert_eq!(read_receipt_check(&missing, "committed-state-bound"), super::support::RAFT_DECISION_DENY);
    assert!(
        crate::roster::lookup::read_receipt_fields(&missing.value)
            .expect("missing fields")
            .committed_read_predicate_ref
            .is_none()
    );
}

#[test]
fn local_stale_reads_are_non_authoritative() {
    // r[verify molten.consensus.read_consistency_modes]
    let runtime = super::support::fixture_runtime();
    let local_stale = crate::roster::read_control_registry(&registry_read(&runtime, RegistryReadSpec {
        mode: crate::vocab::READ_CONSISTENCY_LOCAL_STALE,
        name: "proto:request-response",
    }))
    .expect("local stale read");
    assert_eq!(local_stale.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(local_stale.read_consistency_mode, crate::vocab::READ_CONSISTENCY_LOCAL_STALE);
    assert_eq!(
        read_receipt_check(&local_stale, "local-stale-non-authoritative"),
        super::support::RAFT_DECISION_PASS
    );
    assert_eq!(read_receipt_check(&local_stale, "committed-state-bound"), "diagnostic");
    assert!(
        crate::roster::lookup::read_receipt_fields(&local_stale.value)
            .expect("read fields")
            .committed_read_predicate_ref
            .is_none()
    );

    let unknown_mode = crate::roster::read_control_registry(&registry_read(&runtime, RegistryReadSpec {
        mode: "eventual",
        name: "proto:request-response",
    }))
    .expect_err("unknown read mode denied");
    assert_eq!(unknown_mode.to_string(), "unsupported raft read consistency mode eventual");
}

#[test]
fn version_one_registry_receipts_are_rejected() {
    const PREDICATE_V2: &str = "raft-predicate-receipt-v2";
    let runtime = super::support::fixture_runtime();
    let current_predicate = &runtime.predicate_receipts[0].value;
    assert!(crate::roster::decoding::parse_predicate_receipt(current_predicate).is_ok());
    let trellis_checks =
        molten_preserves_core::build::checks_value(&[("trellis-predicate", "pass"), ("prior-log-binding", "pass")]);
    let v1_predicate = super::support::relabel(current_predicate, (PREDICATE_V2, "raft-predicate-receipt-v1"), 9, &[
        (0, molten_preserves_core::build::string("molten.raft.predicate-receipt.v1")),
        (8, trellis_checks.clone()),
    ]);
    assert!(crate::roster::decoding::parse_predicate_receipt(&v1_predicate).is_err());
    let v2_without_evaluator =
        super::support::relabel(current_predicate, (PREDICATE_V2, PREDICATE_V2), 9, &[(8, trellis_checks)]);
    let error =
        crate::roster::decoding::parse_predicate_receipt(&v2_without_evaluator).expect_err("evaluator check required");
    assert_eq!(error.to_string(), "raft predicate receipt missing passing in-process-registry check");

    let read = committed_read(&runtime, "proto:request-response");
    assert!(crate::roster::lookup::read_receipt_fields(&read.value).is_ok());
    let v1_read = super::support::relabel(&read.value, ("raft-read-receipt-v2", "raft-read-receipt-v1"), 15, &[
        (0, molten_preserves_core::build::string("molten.raft.read-receipt.v1")),
        (
            10,
            molten_preserves_core::build::record("read-index-predicate", vec![molten_preserves_core::build::record(
                "none",
                Vec::new(),
            )]),
        ),
    ]);
    assert!(crate::roster::lookup::read_receipt_fields(&v1_read).is_err());
    let v1_read = crate::roster::RaftReadReceipt { value: v1_read, ..read };
    assert!(
        crate::roster::normalized_raft_read_receipt_value(&v1_read, crate::roster::INITIAL_CONSENSUS_ENGINE_EPOCH)
            .is_err()
    );

    let commit = &runtime.commit_receipts[0].value;
    assert!(crate::roster::decoding::parse_commit_receipt(commit).is_ok());
    let v1_commit = super::support::relabel(commit, ("raft-commit-receipt-v2", "raft-commit-receipt-v1"), 11, &[(
        0,
        molten_preserves_core::build::string("molten.raft.commit-receipt.v1"),
    )]);
    let error = crate::roster::decoding::parse_commit_receipt(&v1_commit).expect_err("v1 commit receipt");
    assert_eq!(error.to_string(), "expected <raft-commit-receipt-v2 ...>");
}

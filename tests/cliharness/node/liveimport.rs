use super::importcases::*;
use super::listen::*;
use crate::suite::support::*;

#[test]
#[ignore = "requires independently provisioned MOLTEN_TEST_SOURCE_TRUST signed producer output"]
fn cli_node_live_ticket_and_authority_import_receipts_work() -> CliResult<()> {
    let dir = temp_dir("cli-node-live-import")?;
    let trust = std::env::var_os(SOURCE_TRUST_ENV);
    let receiver_root = dir.join("receiver-node");
    let sender_root = dir.join("sender-node");
    let bundle_sender_root = dir.join("bundle-sender-node");
    let bundle_apply_root = dir.join("bundle-apply-node");
    let authority_grant = dir.join("authority-grant.preserves");
    let live_ticket = dir.join("live-ticket.preserves");
    let peer_admission = dir.join("peer-admission.preserves");
    let missing_import_request = dir.join("missing-import-request.preserves");
    let missing_import_send_receipt = dir.join("missing-import-send.preserves");
    let workflow_bundle = dir.join("workflow-bundle.preserves");
    let bundle_export = dir.join("workflow-bundle-export.preserves");
    let bundle_verify = dir.join("workflow-bundle-verify.preserves");
    let bundle_gate = dir.join("workflow-bundle-gate.preserves");
    let bundle_apply = dir.join("workflow-bundle-apply.preserves");
    let bundle_reconcile = dir.join("workflow-bundle-reconcile.preserves");
    let bundle_ack = dir.join("workflow-bundle-ack.preserves");
    let bundle_ack_export = dir.join("workflow-bundle-ack-export.preserves");
    let bundle_ack_import = dir.join("workflow-bundle-ack-import.preserves");
    let bundle_protocol_gate = dir.join("workflow-bundle-protocol-gate.preserves");
    let bundle_import = dir.join("workflow-bundle-import.preserves");
    let bundle_import_send_receipt = dir.join("bundle-import-send.preserves");
    let ticket_import = dir.join("ticket-import.preserves");
    let grant_import = dir.join("grant-import.preserves");
    let policy_ref = test_ref("live-import-policy")?;
    let resource_ref = test_ref("live-import-resource")?;
    let case = LiveImportCase {
        receiver_root: &receiver_root,
        sender_root: &sender_root,
        bundle_sender_root: &bundle_sender_root,
        bundle_apply_root: &bundle_apply_root,
        authority_grant: &authority_grant,
        live_ticket: &live_ticket,
        peer_admission: &peer_admission,
        missing_import_request: &missing_import_request,
        missing_import_send_receipt: &missing_import_send_receipt,
        workflow_bundle: &workflow_bundle,
        bundle_export: &bundle_export,
        bundle_verify: &bundle_verify,
        bundle_gate: &bundle_gate,
        bundle_apply: &bundle_apply,
        bundle_reconcile: &bundle_reconcile,
        bundle_ack: &bundle_ack,
        bundle_ack_export: &bundle_ack_export,
        bundle_ack_import: &bundle_ack_import,
        bundle_protocol_gate: &bundle_protocol_gate,
        bundle_import: &bundle_import,
        bundle_import_send_receipt: &bundle_import_send_receipt,
        ticket_import: &ticket_import,
        grant_import: &grant_import,
        policy_ref: policy_ref.as_str(),
        resource_ref: resource_ref.as_str(),
    };

    let refs = prepare_live_import_case(trust.as_deref(), &case)?;
    expect_missing_imports(&case, &refs)?;
    export_and_verify_case(&case)?;
    gate_and_apply_case(&case)?;
    review_missing_receiver(&case)?;
    import_case_and_retry(&case, &refs)?;
    import_ticket_and_grant(&case)?;
    Ok(())
}

pub(super) struct LiveImportCase<'a> {
    pub(super) receiver_root: &'a std::path::Path,
    pub(super) sender_root: &'a std::path::Path,
    pub(super) bundle_sender_root: &'a std::path::Path,
    pub(super) bundle_apply_root: &'a std::path::Path,
    pub(super) authority_grant: &'a std::path::Path,
    pub(super) live_ticket: &'a std::path::Path,
    pub(super) peer_admission: &'a std::path::Path,
    pub(super) missing_import_request: &'a std::path::Path,
    pub(super) missing_import_send_receipt: &'a std::path::Path,
    pub(super) workflow_bundle: &'a std::path::Path,
    pub(super) bundle_export: &'a std::path::Path,
    pub(super) bundle_verify: &'a std::path::Path,
    pub(super) bundle_gate: &'a std::path::Path,
    pub(super) bundle_apply: &'a std::path::Path,
    pub(super) bundle_reconcile: &'a std::path::Path,
    pub(super) bundle_ack: &'a std::path::Path,
    pub(super) bundle_ack_export: &'a std::path::Path,
    pub(super) bundle_ack_import: &'a std::path::Path,
    pub(super) bundle_protocol_gate: &'a std::path::Path,
    pub(super) bundle_import: &'a std::path::Path,
    pub(super) bundle_import_send_receipt: &'a std::path::Path,
    pub(super) ticket_import: &'a std::path::Path,
    pub(super) grant_import: &'a std::path::Path,
    pub(super) policy_ref: &'a str,
    pub(super) resource_ref: &'a str,
}

pub(super) struct LiveImportRefs {
    pub(super) authority_ref: String,
    pub(super) bootstrap_ref: String,
}

pub(super) struct InitNodeSpec<'a> {
    pub(super) node_id: &'a str,
    pub(super) label: &'a str,
}

pub(super) fn init_node(root: &std::path::Path, spec: InitNodeSpec<'_>) -> CliResult<()> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "init", "--state-root"])
            .arg(root)
            .args(["--node-id", spec.node_id])
            .output()?,
        spec.label,
    );
    Ok(())
}

pub(super) fn prepare_live_import_case(
    source_trust: Option<&std::ffi::OsStr>,
    case: &LiveImportCase<'_>,
) -> CliResult<LiveImportRefs> {
    start_state(source_trust, case.receiver_root, StartStateSpec {
        node_id: "node:cli-live-import",
        init_label: "receiver init",
        run_label: "receiver run",
    })?;
    init_node(case.sender_root, InitNodeSpec {
        node_id: "node:cli-live-import-sender",
        label: "sender init",
    })?;
    init_node(case.bundle_sender_root, InitNodeSpec {
        node_id: "node:cli-live-bundle-sender",
        label: "bundle sender init",
    })?;
    init_node(case.bundle_apply_root, InitNodeSpec {
        node_id: "node:cli-live-bundle-apply",
        label: "bundle apply init",
    })?;
    let authority_ref = grant_fixture(GrantArgs {
        root: case.receiver_root,
        grant: case.authority_grant,
        peer: "peer:cli-live-import",
        node: "node:cli-live-import",
        policy_ref: case.policy_ref,
        label: "receiver authority grant",
    })?;
    ticket_export(case.receiver_root, case.live_ticket, case.policy_ref, ExportLabel("receiver live ticket"))?;
    let bootstrap_ref = peer_admit(AdmitArgs {
        root: case.receiver_root,
        receipt: case.peer_admission,
        peer: "peer:cli-live-import",
        policy_ref: case.policy_ref,
        ticket: case.live_ticket,
        label: "receiver peer admit",
    })?;
    write_status_request(StatusRequestArgs {
        path: case.missing_import_request,
        authority_ref: &authority_ref,
        policy_ref: case.policy_ref,
        resource_ref: case.resource_ref,
        label: "missing import request",
    })?;
    debug_assert!(!authority_ref.is_empty());
    debug_assert!(!bootstrap_ref.is_empty());
    Ok(LiveImportRefs {
        authority_ref,
        bootstrap_ref,
    })
}

pub(super) fn expect_missing_imports(case: &LiveImportCase<'_>, refs: &LiveImportRefs) -> CliResult<()> {
    let output = molten_cmd()
        .args(["test", "node", "control-ingress-live-send", "--state-root"])
        .arg(case.sender_root)
        .arg(case.missing_import_request)
        .arg(case.live_ticket)
        .args([
            "--from-peer",
            "peer:cli-live-import",
            "--expected-topic",
            "wrong-topic",
            "--peer-bootstrap",
        ])
        .arg(&refs.bootstrap_ref)
        .args(["--authority"])
        .arg(&refs.authority_ref)
        .args(["--policy"])
        .arg(case.policy_ref)
        .args(["--resource"])
        .arg(case.resource_ref)
        .args(["--receipt-out"])
        .arg(case.missing_import_send_receipt)
        .output()?;
    assert_success(&output, "live send missing imports deny receipt");
    let text = molten::codec::to_text(&read_preserves(case.missing_import_send_receipt)?)?;
    assert!(text.contains("live-ticket-import"));
    assert!(text.contains("authority-grant-import"));
    assert!(text.contains("ticket topic node-control does not match expected wrong-topic"));
    assert!(text.contains("receiver-ticket-expected"));
    assert!(text.contains("sender-state-root-evidence"));
    Ok(())
}

use super::runner::*;

pub(crate) struct StatusRequestArgs<'a> {
    pub(crate) path: &'a std::path::Path,
    pub(crate) authority_ref: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) resource_ref: &'a str,
    pub(crate) label: &'a str,
}

pub(crate) fn write_status_request(args: StatusRequestArgs<'_>) -> CliResult<()> {
    let flags = [
        "test",
        "node",
        "control-request",
        "--operation",
        "status",
        "--authority",
    ];
    let output = molten_cmd()
        .args(flags)
        .arg(args.authority_ref)
        .args(["--policy", args.policy_ref, "--resource", args.resource_ref])
        .arg("--out")
        .arg(args.path)
        .output()?;
    assert_success(&output, args.label);
    debug_assert!(args.path.is_file());
    debug_assert!(!args.authority_ref.is_empty());
    Ok(())
}

pub(crate) struct GrantArgs<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) grant: &'a std::path::Path,
    pub(crate) peer: &'a str,
    pub(crate) node: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) label: &'a str,
}

pub(crate) fn grant_fixture(args: GrantArgs<'_>) -> CliResult<String> {
    let flags = ["test", "node", "authority-grant-fixture", "--state-root"];
    let peer = [
        "--peer",
        args.peer,
        "--node",
        args.node,
        "--operation",
        "status",
        "--policy",
    ];
    let output = molten_cmd()
        .args(flags)
        .arg(args.root)
        .args(peer)
        .arg(args.policy_ref)
        .arg("--out")
        .arg(args.grant)
        .output()?;
    assert_success(&output, args.label);
    let hash = molten::codec::canonical_hash(&read_preserves(args.grant)?)?;
    debug_assert!(args.grant.is_file());
    debug_assert!(!hash.is_empty());
    Ok(hash)
}

pub(crate) struct ExportLabel<'a>(pub(crate) &'a str);

pub(crate) fn ticket_export(
    root: &std::path::Path,
    ticket: &std::path::Path,
    policy_ref: &str,
    label: ExportLabel<'_>,
) -> CliResult<()> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "live-ticket-export", "--state-root"])
            .arg(root)
            .args(["--policy"])
            .arg(policy_ref)
            .args(["--out"])
            .arg(ticket)
            .output()?,
        label.0,
    );
    Ok(())
}

pub(crate) struct AdmitArgs<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) receipt: &'a std::path::Path,
    pub(crate) peer: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) ticket: &'a std::path::Path,
    pub(crate) label: &'a str,
}

pub(crate) fn peer_admit(args: AdmitArgs<'_>) -> CliResult<String> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "live-peer-admit", "--state-root"])
            .arg(args.root)
            .args(["--peer", args.peer, "--policy"])
            .arg(args.policy_ref)
            .args(["--receipt-out"])
            .arg(args.receipt)
            .arg(args.ticket)
            .output()?,
        args.label,
    );
    Ok(molten::codec::canonical_hash(&read_preserves(args.receipt)?)?)
}

pub(crate) struct SendArgs<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) request: &'a std::path::Path,
    pub(crate) ticket: &'a std::path::Path,
    pub(crate) peer: &'a str,
    pub(crate) bootstrap_ref: &'a str,
    pub(crate) authority_ref: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) resource_ref: &'a str,
}

pub(crate) fn send_cmd(args: &SendArgs<'_>) -> std::process::Command {
    let mut command = molten_cmd();
    command
        .args(["test", "node", "control-ingress-live-send", "--state-root"])
        .arg(args.root)
        .arg(args.request)
        .arg(args.ticket)
        .args(["--from-peer", args.peer, "--peer-bootstrap"])
        .arg(args.bootstrap_ref)
        .args(["--authority"])
        .arg(args.authority_ref)
        .args(["--policy"])
        .arg(args.policy_ref)
        .args(["--resource"])
        .arg(args.resource_ref);
    command
}

pub(crate) fn expect_no_address(
    args: &SendArgs<'_>,
    transport_receipt: &std::path::Path,
    receipt: &std::path::Path,
) -> CliResult<()> {
    let sent = send_cmd(args)
        .args(["--transport-receipt-out"])
        .arg(transport_receipt)
        .args(["--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&sent, "node live send deny no address");
    assert!(stdout(&sent).contains("transport_receipt=none"));
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-live-send-receipt");
    assert!(!transport_receipt.exists());
    let text = molten::codec::to_text(&read_preserves(receipt)?)?;
    assert!(text.contains("ticket has no endpoint addresses"));
    Ok(())
}

pub(crate) fn expect_mismatch(args: &SendArgs<'_>, operation_ref: &str, receipt: &std::path::Path) -> CliResult<()> {
    let output = send_cmd(args)
        .args(["--operation-id"])
        .arg(operation_ref)
        .args(["--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, "node live send deny operation mismatch");
    let text = molten::codec::to_text(&read_preserves(receipt)?)?;
    assert!(text.contains("operation-id"));
    Ok(())
}

pub(crate) struct BundleArgs<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) ticket: &'a std::path::Path,
    pub(crate) peer_admission: &'a std::path::Path,
    pub(crate) authority_grant: &'a std::path::Path,
    pub(crate) send_receipt: &'a std::path::Path,
    pub(crate) service_receipt: &'a std::path::Path,
    pub(crate) receipt: &'a std::path::Path,
}

pub(crate) fn expect_missing_receive(args: BundleArgs<'_>) -> CliResult<()> {
    let output = molten_cmd()
        .args(["test", "node", "live-workflow-bundle", "--state-root"])
        .arg(args.root)
        .args(["--ticket"])
        .arg(args.ticket)
        .args(["--peer-admission"])
        .arg(args.peer_admission)
        .args(["--authority-grant"])
        .arg(args.authority_grant)
        .args(["--send-receipt"])
        .arg(args.send_receipt)
        .args(["--service-receipt"])
        .arg(args.service_receipt)
        .args(["--receipt-out"])
        .arg(args.receipt)
        .output()?;
    assert_success(&output, "node live workflow bundle deny");
    assert!(stdout(&output).contains("decision=deny"));
    assert_eq!(molten::journal::artifact_kind(&read_preserves(args.receipt)?), "node-control-live-workflow-receipt");
    let text = molten::codec::to_text(&read_preserves(args.receipt)?)?;
    assert!(text.contains("missing receive receipt"));
    Ok(())
}

pub(crate) struct LoopbackArgs<'a> {
    pub(crate) root: &'a std::path::Path,
    pub(crate) request: &'a std::path::Path,
    pub(crate) publish: &'a std::path::Path,
    pub(crate) receive: &'a std::path::Path,
    pub(crate) bootstrap_ref: &'a str,
    pub(crate) authority_ref: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) resource_ref: &'a str,
}

pub(crate) fn run_loopback(args: LoopbackArgs<'_>) -> CliResult<()> {
    let output = molten_cmd()
        .args(["test", "node", "control-ingress-live-loopback", "--state-root"])
        .arg(args.root)
        .args([
            "--from-peer",
            "peer:cli-live",
            "--to-node",
            "node:cli-live",
            "--peer-bootstrap",
        ])
        .arg(args.bootstrap_ref)
        .args(["--authority"])
        .arg(args.authority_ref)
        .args(["--policy"])
        .arg(args.policy_ref)
        .args(["--resource"])
        .arg(args.resource_ref)
        .args(["--publish-receipt-out"])
        .arg(args.publish)
        .args(["--receive-receipt-out"])
        .arg(args.receive)
        .arg(args.request)
        .output()?;
    assert_success(&output, "node live ingress loopback");
    assert!(stdout(&output).contains("enqueued=yes"));
    assert_eq!(
        molten::journal::artifact_kind(&read_preserves(args.publish)?),
        "node-control-live-transport-receipt"
    );
    assert_eq!(
        molten::journal::artifact_kind(&read_preserves(args.receive)?),
        "node-control-live-transport-receipt"
    );
    Ok(())
}

pub(crate) struct EnvelopeArgs<'a> {
    pub(crate) path: &'a std::path::Path,
    pub(crate) request: &'a std::path::Path,
    pub(crate) bootstrap_ref: &'a str,
    pub(crate) authority_ref: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) resource_ref: &'a str,
    pub(crate) label: &'a str,
}

pub(crate) fn write_envelope(args: EnvelopeArgs<'_>) -> CliResult<String> {
    assert_success(
        &molten_cmd()
            .args([
                "test",
                "node",
                "control-ingress-build",
                "--from-peer",
                "peer:cli",
                "--to-node",
                "node:cli-ingress",
                "--peer-bootstrap",
            ])
            .arg(args.bootstrap_ref)
            .args(["--authority"])
            .arg(args.authority_ref)
            .args(["--policy"])
            .arg(args.policy_ref)
            .args(["--resource"])
            .arg(args.resource_ref)
            .args(["--out"])
            .arg(args.path)
            .arg(args.request)
            .output()?,
        args.label,
    );
    let value = read_preserves(args.path)?;
    assert_eq!(molten::journal::artifact_kind(&value), "node-control-ingress-envelope");
    debug_assert!(args.path.is_file());
    Ok(molten::codec::canonical_hash(&value)?)
}

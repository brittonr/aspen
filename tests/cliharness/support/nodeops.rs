use super::runner::*;

pub(crate) struct StartArgs<'a> {
    pub(crate) source_trust: Option<&'a std::ffi::OsStr>,
    pub(crate) root: &'a std::path::Path,
    pub(crate) config: &'a std::path::Path,
    pub(crate) startup: &'a std::path::Path,
}

pub(crate) fn start_case(args: StartArgs<'_>) -> CliResult<()> {
    let init = molten_cmd()
        .args(["node", "init", "--state-root"])
        .arg(args.root)
        .args(["--node-id", "node:cli", "--config-out"])
        .arg(args.config)
        .output()?;
    assert_success(&init, "node init");
    assert_eq!(molten::journal::artifact_kind(&read_preserves(args.config)?), "node-config");

    let run = source_gated_node_command(args.source_trust, args.root)?
        .args(["node", "run", "--state-root"])
        .arg(args.root)
        .args(["--startup-out"])
        .arg(args.startup)
        .output()?;
    assert_success(&run, "node run");
    assert_eq!(molten::journal::artifact_kind(&read_preserves(args.startup)?), "node-startup-receipt");
    Ok(())
}

pub(crate) struct OpArgs<'a> {
    pub(crate) name: &'a str,
    pub(crate) out: &'a std::path::Path,
    pub(crate) authority_ref: &'a str,
    pub(crate) policy_ref: &'a str,
    pub(crate) resource_ref: &'a str,
    pub(crate) label: &'a str,
}

pub(crate) fn write_op(args: OpArgs<'_>) -> CliResult<()> {
    let output = molten_cmd()
        .args(["node", "control-request", "--operation"])
        .arg(args.name)
        .args(["--authority"])
        .arg(args.authority_ref)
        .args(["--policy"])
        .arg(args.policy_ref)
        .args(["--resource"])
        .arg(args.resource_ref)
        .args(["--out"])
        .arg(args.out)
        .output()?;
    assert_success(&output, args.label);
    Ok(())
}

pub(crate) fn submit_op(
    root: &std::path::Path,
    request: &std::path::Path,
    receipt: &std::path::Path,
    label: &str,
) -> CliResult<()> {
    let output = molten_cmd()
        .args(["node", "control-submit", "--state-root"])
        .arg(root)
        .arg(request)
        .args(["--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, label);
    Ok(())
}

pub(crate) fn dispatch_op(root: &std::path::Path, receipt: &std::path::Path, label: &str) -> CliResult<()> {
    let output = molten_cmd()
        .args(["node", "control-dispatch", "--state-root"])
        .arg(root)
        .args(["--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, label);
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-receipt");
    Ok(())
}

pub(crate) fn expect_running(
    root: &std::path::Path,
    health: &std::path::Path,
    receipt: &std::path::Path,
) -> CliResult<()> {
    let output = molten_cmd()
        .args(["node", "status", "--state-root"])
        .arg(root)
        .args(["--health-out"])
        .arg(health)
        .args(["--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, "node status");
    assert!(stdout(&output).contains("node status running"));
    assert_eq!(molten::journal::artifact_kind(&read_preserves(health)?), "node-health-receipt");
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-receipt");
    Ok(())
}

pub(crate) fn expect_stop_loop(
    source_trust: Option<&std::ffi::OsStr>,
    root: &std::path::Path,
    shutdown: &std::path::Path,
    receipt: &std::path::Path,
) -> CliResult<()> {
    let output = source_gated_node_command(source_trust, root)?
        .args(["node", "run-loop", "--state-root"])
        .arg(root)
        .args(["--max-requests", "4", "--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, "node socket shutdown loop");
    assert_eq!(molten::journal::artifact_kind(&read_preserves(shutdown)?), "node-shutdown-receipt");
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-loop-receipt");
    Ok(())
}

pub(crate) struct StartStateSpec<'a> {
    pub(crate) node_id: &'a str,
    pub(crate) init_label: &'a str,
    pub(crate) run_label: &'a str,
}

pub(crate) fn start_state(
    source_trust: Option<&std::ffi::OsStr>,
    root: &std::path::Path,
    spec: StartStateSpec<'_>,
) -> CliResult<()> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "init", "--state-root"])
            .arg(root)
            .args(["--node-id", spec.node_id])
            .output()?,
        spec.init_label,
    );
    let run = source_gated_node_command(source_trust, root)?
        .args(["test", "node", "run", "--state-root"])
        .arg(root)
        .output()?;
    assert_success(&run, spec.run_label);
    Ok(())
}

pub(crate) fn publish_envelope(
    root: &std::path::Path,
    envelope: &std::path::Path,
    receipt: &std::path::Path,
    label: &str,
) -> CliResult<()> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "control-ingress-publish", "--state-root"])
            .arg(root)
            .arg(envelope)
            .args(["--receipt-out"])
            .arg(receipt)
            .output()?,
        label,
    );
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-ingress-receipt");
    Ok(())
}

pub(crate) struct DeliverLabel<'a>(pub(crate) &'a str);

pub(crate) fn deliver_envelope(
    root: &std::path::Path,
    envelope_ref: &str,
    receipt: &std::path::Path,
    label: DeliverLabel<'_>,
) -> CliResult<()> {
    assert_success(
        &molten_cmd()
            .args(["test", "node", "control-ingress-deliver", "--state-root"])
            .arg(root)
            .arg(envelope_ref)
            .args(["--receipt-out"])
            .arg(receipt)
            .output()?,
        label.0,
    );
    assert_eq!(molten::journal::artifact_kind(&read_preserves(receipt)?), "node-control-ingress-receipt");
    Ok(())
}

pub(crate) fn run_once(
    source_trust: Option<&std::ffi::OsStr>,
    root: &std::path::Path,
    receipt: &std::path::Path,
    label: &str,
) -> CliResult<std::process::Output> {
    let output = source_gated_node_command(source_trust, root)?
        .args(["test", "node", "run-loop", "--state-root"])
        .arg(root)
        .args(["--max-requests", "1", "--receipt-out"])
        .arg(receipt)
        .output()?;
    assert_success(&output, label);
    Ok(output)
}

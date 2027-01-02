type Command = super::ProtocolCommand;
type Outcome<T> = molten::failures::Result<T>;

struct InstallPaths {
    manifest: std::path::PathBuf,
    out: std::path::PathBuf,
}

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Install { manifest, out } => run_install(InstallPaths { manifest, out }),
        Command::RunRequestResponse { out } => run_request_response(out),
        Command::GateLifecycle { dir, receipt_out } => run_gate_lifecycle(dir, receipt_out),
        Command::Show { receipt } => run_show(receipt),
    }
}

fn run_install(paths: InstallPaths) -> Outcome<()> {
    let InstallPaths { manifest, out } = paths;
    let manifest_value = crate::app::shared::io::read_preserves_file(&manifest)?;
    let install =
        molten::conversation::install_protocol_manifest_value(&molten::codec::packed_from_iovalue(&manifest_value)?)?;
    super::io::write_install(&out, &manifest_value, &install)?;
    println!(
        "protocol install decision={} receipt={} protocol={} endpoints={} out={}",
        install.decision,
        install.receipt_ref,
        install.manifest.protocol_id,
        install.endpoints.len(),
        out.display()
    );
    Ok(())
}

fn run_request_response(out: std::path::PathBuf) -> Outcome<()> {
    let lifecycle = molten::conversation::request_response_lifecycle()?;
    super::io::write_lifecycle(&out, &lifecycle)?;
    println!(
        "protocol request-response receipt={} operations={} out={}",
        lifecycle.install.receipt_ref,
        lifecycle.operations.len(),
        out.display()
    );
    Ok(())
}

fn run_gate_lifecycle(dir: std::path::PathBuf, receipt_out: Option<std::path::PathBuf>) -> Outcome<()> {
    let gate = molten::conversation::gate_protocol_session_lifecycle(super::io::read_lifecycle_gate_input(&dir)?)?;
    super::io::emit_named_receipt(receipt_out.as_ref(), "protocol session gate receipt", &gate.value)?;
    println!(
        "protocol session gate {} install={} protocol={} sessions={} operations={} diagnostics={}",
        gate.decision,
        gate.install_ref,
        gate.protocol_ref,
        gate.session_ids.len(),
        gate.operation_count,
        gate.diagnostics.len()
    );
    Ok(())
}

fn run_show(receipt: std::path::PathBuf) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&receipt)?;
    let packed = molten::codec::packed_from_iovalue(&value)?;
    println!("{}", molten::conversation::protocol_summary(&packed)?);
    Ok(())
}

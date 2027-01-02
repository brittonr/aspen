pub(crate) fn shutdown(input: super::command::health::Shutdown) -> molten::failures::Result<()> {
    let super::command::health::Shutdown {
        startup,
        adapters,
        drained_jobs,
        index_receipt_refs,
        receipt_out,
    } = input;
    let adapter_receipts = parse_adapter_receipt_args(&adapters)?;
    let receipt = molten::kernel::node_shutdown_receipt_value(&molten::kernel::ShutdownReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: &startup,
        adapter_receipts: &adapter_receipts,
        drained_job_refs: &drained_jobs,
        index_receipt_refs: &index_receipt_refs,
        diagnostics: &[],
    })?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "node shutdown receipt", &receipt)?;
    let receipt_ref = molten::codec::canonical_hash(&receipt)?;
    println!("node shutdown receipt={receipt_ref}");
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(receipt.is_record());
    Ok(())
}

pub(crate) fn restart(input: super::command::health::Restart) -> molten::failures::Result<()> {
    let super::command::health::Restart {
        startup_receipt,
        shutdown,
        index_receipt_refs,
        head_refs,
        open_job_refs,
        receipt_out,
    } = input;
    let startup_value = crate::app::shared::io::read_preserves_file(&startup_receipt)?;
    let startup = molten::kernel::parse_node_startup_receipt(&startup_value)?;
    let receipt = molten::kernel::node_restart_health_receipt_value(&molten::kernel::RestartHealthReceiptValueInput {
        startup_receipt: &startup,
        shutdown_receipt_ref: shutdown.as_deref(),
        index_receipt_refs: &index_receipt_refs,
        head_refs: &head_refs,
        open_job_refs: &open_job_refs,
        diagnostics: &[],
    })?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "node health receipt", &receipt)?;
    let receipt_ref = molten::codec::canonical_hash(&receipt)?;
    println!("node health receipt={receipt_ref}");
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(receipt.is_record());
    Ok(())
}

fn parse_adapter_receipt_args(args: &[String]) -> molten::failures::Result<Vec<molten::kernel::NodeAdapterReceiptRef>> {
    args.iter()
        .map(|arg| {
            let (name, receipt_ref) = arg.split_once('=').ok_or_else(|| {
                molten::failures::Failure::invalid_harness(format!(
                    "node adapter receipt arg `{arg}` must be name=blake3:ref"
                ))
            })?;
            Ok(molten::kernel::NodeAdapterReceiptRef {
                name: name.to_string(),
                receipt_ref: receipt_ref.to_string(),
            })
        })
        .collect()
}

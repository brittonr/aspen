const LIFECYCLE_INDEX_LIMIT: usize = 256;
const _: () = assert!(LIFECYCLE_INDEX_LIMIT > 0);

type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;
type Packed = molten_preserves_core::model::PackedValue;

pub(super) fn write_install(
    out: &std::path::Path,
    manifest_value: &preserves::IOValue,
    install: &molten::conversation::InstallReceipt,
) -> Outcome<()> {
    std::fs::create_dir_all(out).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_file(&out.join("manifest.preserves"), &molten::codec::to_text(manifest_value)?)?;
    crate::app::shared::io::write_file(
        &out.join("install-receipt.preserves"),
        &crate::app::shared::io::packed_text(&install.value)?,
    )?;
    crate::app::shared::io::write_file(
        &out.join("summary.txt"),
        &molten::conversation::protocol_summary(&install.value)?,
    )?;
    let endpoints_dir = out.join("endpoints");
    std::fs::create_dir_all(&endpoints_dir).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_indexed_packed_values(
        &endpoints_dir,
        "endpoint",
        &install.endpoints.iter().map(|endpoint| endpoint.value.clone()).collect::<Vec<_>>(),
    )
}

pub(super) fn write_lifecycle(
    out: &std::path::Path,
    lifecycle: &molten::conversation::RequestResponseLifecycle,
) -> Outcome<()> {
    write_install(out, &molten::codec::iovalue_from_packed(&lifecycle.manifest_value)?, &lifecycle.install)?;
    crate::app::shared::io::write_indexed_packed_values(
        out,
        "initial-state",
        &lifecycle.initial_states.iter().map(|state| state.value.clone()).collect::<Vec<_>>(),
    )?;
    let mut messages = Vec::with_capacity(lifecycle.operations.len());
    let mut receipts = Vec::with_capacity(lifecycle.operations.len());
    let mut next_states = Vec::with_capacity(lifecycle.operations.len());
    for operation in &lifecycle.operations {
        if let Some(message) = &operation.message {
            messages.push(message.value.clone());
        }
        receipts.push(operation.receipt.value.clone());
        if let Some(state) = &operation.next_state {
            next_states.push(state.value.clone());
        }
    }
    debug_assert_eq!(receipts.len(), lifecycle.operations.len(), "operation receipts must match operations count");
    debug_assert!(messages.len() <= lifecycle.operations.len(), "messages cannot exceed operations count");
    crate::app::shared::io::write_indexed_packed_values(out, "message", &messages)?;
    crate::app::shared::io::write_indexed_packed_values(out, "operation", &receipts)?;
    crate::app::shared::io::write_indexed_packed_values(out, "next-state", &next_states)
}

pub(super) fn read_lifecycle_gate_input(dir: &std::path::Path) -> Outcome<molten::conversation::LifecycleGateInput> {
    Ok(molten::conversation::LifecycleGateInput {
        install_receipt: molten::codec::packed_from_iovalue(&crate::app::shared::io::read_preserves_file(
            &dir.join("install-receipt.preserves"),
        )?)?,
        initial_states: read_indexed_values(dir, "initial-state")?,
        operation_receipts: read_indexed_values(dir, "operation")?,
        messages: read_indexed_values(dir, "message")?,
        next_states: read_indexed_values(dir, "next-state")?,
    })
}

pub(super) fn emit_named_receipt(path: Option<&FilePath>, label: &str, receipt: &Packed) -> Outcome<()> {
    let receipt_text = crate::app::shared::io::packed_text(receipt)?;
    if let Some(path) = path {
        crate::app::shared::io::write_file(path, &receipt_text)?;
        println!("{label} written to {}", path.display());
    } else {
        println!("{receipt_text}");
    }
    Ok(())
}

fn read_indexed_values(dir: &std::path::Path, prefix: &str) -> Outcome<Vec<Packed>> {
    let mut values = Vec::with_capacity(LIFECYCLE_INDEX_LIMIT.min(16));
    for index in 0..LIFECYCLE_INDEX_LIMIT {
        let path = dir.join(format!("{prefix}-{index}.preserves"));
        if !path.exists() {
            return Ok(values);
        }
        values.push(molten::codec::packed_from_iovalue(&crate::app::shared::io::read_preserves_file(&path)?)?);
    }
    let overflow_path = dir.join(format!("{prefix}-{LIFECYCLE_INDEX_LIMIT}.preserves"));
    if overflow_path.exists() {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "protocol lifecycle {prefix} evidence exceeds index limit"
        )));
    }
    Ok(values)
}

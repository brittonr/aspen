use super::*;

pub(super) fn apply_step(
    state_root: &std::path::Path,
    claim_path: &std::path::Path,
    signature_path: &std::path::Path,
) -> molten::failures::Result<()> {
    let claim = molten::world_head::parse_canonical_tip_claim(&std::fs::read(claim_path)?)?;
    let signature: SignatureDocument = serde_json::from_slice(&std::fs::read(signature_path)?)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("parse world-head signature: {error}")))?;
    let _ = bytes_from_hex(&signature.public_key_hex)?;
    let _ = bytes_from_hex(&signature.signature_hex)?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_head::LocalTipLedger::open(&storage)?;
    let observed = store
        .read_head(&claim.claim.branch_id)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("read world head: {error}")))?;
    debug_assert!(!state_root.as_os_str().is_empty(), "state_root path must be non-empty");
    debug_assert!(!claim.claim.branch_id.as_str().is_empty(), "tip claim branch_id must be non-empty");
    println!("claim_ref={}", claim.claim_ref);
    println!("observed_state={}", if observed.is_some() { "present" } else { "absent" });
    println!("decision=denied");
    println!("issue=current-authority-adapter-unavailable");
    Err(molten::failures::Failure::invalid_harness(
        "standalone world-head advance is disabled until a current authority adapter is composed",
    ))
}

pub(super) fn conflicts(
    state_root: &std::path::Path,
    branch: &str,
    out_dir: Option<&std::path::Path>,
) -> molten::failures::Result<()> {
    let branch = molten_core::world_head::TipBranchId::new(branch).map_err(head_reference_error)?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_head::LocalTipLedger::open(&storage)?;
    let records = store
        .read_conflicts(&branch)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("read world-head conflicts: {error}")))?;
    debug_assert!(!branch.as_str().is_empty(), "world-head branch id must be non-empty");
    debug_assert!(!state_root.as_os_str().is_empty(), "state_root path must be non-empty");
    println!("branch={branch}");
    println!("conflict_count={}", records.len());
    if let Some(out_dir) = out_dir {
        std::fs::create_dir_all(out_dir)?;
        for bytes in &records {
            let reference = molten::codec::content_ref_from_bytes(bytes);
            let digest = molten::codec::content_ref_hex(&reference)?;
            std::fs::write(out_dir.join(format!("{digest}.preserves")), bytes)?;
        }
    }
    Ok(())
}

pub(super) fn reconcile(state_root: &std::path::Path, branch: &str) -> molten::failures::Result<()> {
    inspect(state_root, branch)?;
    println!("reconciliation=manual-review-required");
    println!("automatic-head-selection=disabled");
    Ok(())
}

pub(super) fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().saturating_mul(HEX_CHARACTERS_PER_BYTE));
    for byte in bytes {
        use std::fmt::Write;
        let write_result = write!(&mut output, "{byte:02x}");
        assert!(write_result.is_ok(), "writing to String must succeed");
    }
    output
}

pub(super) fn bytes_from_hex(value: &str) -> molten::failures::Result<Vec<u8>> {
    if !value.len().is_multiple_of(HEX_CHARACTERS_PER_BYTE) {
        return Err(molten::failures::Failure::invalid_harness("hex value has an odd length"));
    }
    value
        .as_bytes()
        .chunks_exact(HEX_CHARACTERS_PER_BYTE)
        .map(|pair| {
            let text = std::str::from_utf8(pair)
                .map_err(|_| molten::failures::Failure::invalid_harness("hex value is not UTF-8"))?;
            u8::from_str_radix(text, 16)
                .map_err(|_| molten::failures::Failure::invalid_harness("hex value contains an invalid byte"))
        })
        .collect()
}

pub(super) fn head_reference_error(error: molten_core::world_head::TipPointerError) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("invalid world-head reference: {error}"))
}

pub(super) fn commit_reference_error(
    error: molten_core::world_commit::RevisionPointerError,
) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}

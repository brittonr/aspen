//! The materialization receipt that seals a candidate bundle's member files.

const RECEIPT_FILE: &str = "materialization-receipt.preserves";

pub(super) fn policy() -> crate::failures::Result<crate::materialization::Policy> {
    crate::materialization::Policy::bounded(
        "retention-candidate-bundle-v1",
        crate::materialization::ReplacementPolicy::ReplaceRegularFiles,
    )
}

/// Every member file except the receipt, read under the policy bounds.
fn member_payloads(
    root: &crate::local_store::ArtifactStoreRoot,
    policy: &crate::materialization::Policy,
) -> crate::failures::Result<Vec<crate::materialization::Payload>> {
    let source = crate::materialization::SourceDirectoryRoot::from_dir(root.root().try_clone_dir()?);
    let paths = source.list_regular_files_recursive(policy)?;
    let mut payloads = Vec::with_capacity(paths.len());
    for path in paths {
        if path.as_str() == RECEIPT_FILE {
            continue;
        }
        payloads.push(crate::materialization::Payload::new(
            path.as_str(),
            source.read_path(&path, policy.max_member_bytes)?,
        ));
    }
    Ok(payloads)
}

/// Rematerializes every member, writes the receipt, and checks it reads back unchanged.
pub(super) fn finalize(
    root: &crate::local_store::ArtifactStoreRoot,
) -> crate::failures::Result<crate::materialization::Receipt> {
    // r[impl molten.filesystem_materialization.receipt]
    let policy = policy()?;
    let payloads = member_payloads(root, &policy)?;
    let plan = crate::materialization::plan_payloads(&policy, &payloads)?;
    let destination = crate::materialization::Root::from_dir(root.root().try_clone_dir()?);
    let receipt = destination.materialize(&plan, &payloads)?;
    crate::materialization::validate_receipt(&receipt)?;
    let receipt_path = super::layout::bundle_path(RECEIPT_FILE)?;
    root.root().write(&receipt_path, crate::codec::to_text(&receipt.value)?.as_bytes())?;
    let readback = super::layout::read_io(root, &receipt_path)?;
    if crate::materialization::parse_receipt(&readback)? != receipt {
        return Err(crate::failures::Failure::invalid_harness(
            "retention candidate materialization receipt changed during publication",
        ));
    }
    Ok(receipt)
}

/// Checks that the members on disk are exactly the ones the receipt planned.
pub(super) fn verify(root: &crate::local_store::ArtifactStoreRoot) -> crate::failures::Result<()> {
    let policy = policy()?;
    let receipt_value = super::layout::read_io(root, &super::layout::bundle_path(RECEIPT_FILE)?)?;
    let receipt = crate::materialization::parse_receipt(&receipt_value)?;
    let observed = crate::materialization::plan_payloads(&policy, &member_payloads(root, &policy)?)?;
    if observed.plan_ref != receipt.plan_ref || observed.value != receipt.plan_value {
        return Err(crate::failures::Failure::invalid_harness(
            "retention candidate members do not match materialization receipt",
        ));
    }
    Ok(())
}

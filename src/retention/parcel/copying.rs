//! Copies the explained GC and retention artifacts into a bundle's artifact groups.

type Shelf<'a> = super::super::stockroom::Shelf<'a>;
type Reader = fn(&Shelf<'_>, &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue>;

fn plan(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::sweep::draft::read_gc_plan(store, reference)?.value)
}

fn apply(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::sweep::commit::read_gc_apply(store, reference)?.value)
}

fn execution(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::sweep::launch::read_gc_execution_gate(store, reference)?.value)
}

fn audit(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::sweep::trail::read_gc_audit(store, reference)?.value)
}

fn receipt(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::holds::verdict::read_receipt(store, reference)?.value)
}

fn tombstone(store: &Shelf<'_>, reference: &str) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::holds::verdict::read_tombstone(store, reference)?.value)
}

/// The copied artifact refs and the missing-artifact diagnostics, each sorted and deduplicated.
pub(super) fn export_groups(
    store: &Shelf<'_>,
    bundle_root: &crate::local_store::ArtifactStoreRoot,
    explain: &molten_retention_core::review::survey::CandidateExplain,
) -> crate::failures::Result<(Vec<String>, Vec<String>)> {
    let groups: [(&str, &[String], Reader); 6] = [
        ("gc-plans", &explain.gc_plan_refs, plan),
        ("gc-applies", &explain.gc_apply_refs, apply),
        ("gc-executes", &explain.gc_execution_refs, execution),
        ("gc-audits", &explain.gc_audit_refs, audit),
        ("receipts", &explain.retention_receipt_refs, receipt),
        ("tombstones", &explain.tombstone_refs, tombstone),
    ];
    let mut artifact_refs = Vec::new();
    let mut diagnostics = Vec::new();
    for (directory, refs, read) in groups {
        bundle_root.root().create_dir_all(&super::layout::bundle_path(&format!("artifacts/{directory}"))?)?;
        for reference in refs {
            let Ok(value) = read(store, reference) else {
                let note = format!("retention-bundle-missing-artifact:{reference}");
                molten_retention_core::guard::push_note(&mut diagnostics, note, "retention bundle diagnostics")?;
                continue;
            };
            super::layout::write_value(
                bundle_root,
                &super::layout::artifact_path(super::layout::ArtifactDir(directory), reference)?,
                &value,
            )?;
            let maximum = molten_retention_core::vocab::MAX_REFS;
            molten_retention_core::guard::push_bounded(
                &mut artifact_refs,
                reference.clone(),
                maximum,
                "retention bundle artifact refs",
            )?;
        }
    }
    artifact_refs.sort();
    artifact_refs.dedup();
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(u64::try_from(artifact_refs.len()).is_ok_and(|n| n <= molten_retention_core::vocab::MAX_REFS));
    debug_assert!(artifact_refs.windows(2).all(|pair| pair[0] < pair[1]));
    Ok((artifact_refs, diagnostics))
}

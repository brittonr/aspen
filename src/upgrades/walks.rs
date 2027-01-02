//! Ledger and artifact-registry walks: the dependency impact set and cleanup admission.

use molten_preserves_core::bounded::VecSink;

use super::*;

type Failure = crate::failures::Failure;
type Path = std::path::Path;
type Result<T, E = Failure> = std::result::Result<T, E>;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

const MAX_UPGRADE_DIAGNOSTICS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_DIAGNOSTICS;
const MAX_UPGRADE_REFS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_REFS;

/// The seeds and every ledger artifact whose text names an impacted ref, to a fixed point.
pub fn compute_impact_set(ledger_root: &Path, seed_refs: &[String]) -> Result<Vec<String>> {
    molten_catalog_upgrades_core::migrations::validate_impact_seeds(seed_refs)?;
    let mut artifacts = Vec::new();
    for entry in crate::journal::list_artifacts(ledger_root)? {
        let value = crate::journal::read_artifact(ledger_root, &entry.artifact_ref)?;
        let text = crate::codec::to_text(&value)?;
        let label = "upgrade impact artifacts";
        molten_preserves_core::bounded::push(&mut artifacts, (entry.artifact_ref, text), MAX_UPGRADE_REFS, label)?;
    }
    Ok(molten_catalog_upgrades_core::migrations::impacted_refs(seed_refs, &artifacts))
}

pub fn cleanup_admission(root: &UpgradeStore, ledger_root: &Path, artifact_ref: &str) -> Result<UpgradeReceipt> {
    cleanup_admission_with_registry(root, ledger_root, None, artifact_ref)
}

/// Admits cleanup of `artifact_ref` only when no name pointer, stored plan or receipt, registry
/// dependent, or other ledger artifact retains it.
pub fn cleanup_admission_with_registry(
    root: &UpgradeStore,
    ledger_root: &Path,
    registry_root: Option<&Path>,
    artifact_ref: &str,
) -> Result<UpgradeReceipt> {
    shelf::ensure_dirs(root)?;
    molten_catalog_upgrades_core::migrations::validate_cleanup_target(artifact_ref)?;
    let mut diagnostics = Vec::new();
    store_holders(root, artifact_ref, &mut diagnostics)?;
    if let Some(registry_root) = registry_root {
        for diagnostic in crate::objects::reference_diagnostics(registry_root, artifact_ref)? {
            push_holder(&mut diagnostics, diagnostic)?;
        }
    }
    ledger_holders(ledger_root, artifact_ref, &mut diagnostics)?;
    let receipt_value = molten_catalog_upgrades_core::migrations::cleanup_receipt_value(artifact_ref, &diagnostics)?;
    super::lifecycle::issue_receipt(root, &receipt_value)
}

fn push_holder(diagnostics: &mut impl VecSink<String>, diagnostic: String) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(
        diagnostics,
        diagnostic,
        MAX_UPGRADE_DIAGNOSTICS,
        "upgrade cleanup diagnostics",
    )?)
}

/// Name pointers, stored plans and stored receipts that name `artifact_ref`.
fn store_holders(root: &UpgradeStore, artifact_ref: &str, diagnostics: &mut impl VecSink<String>) -> Result<()> {
    for pointer in shelf::read_name_pointers(root)? {
        if pointer.artifact_ref == artifact_ref || pointer.previous_ref.as_deref() == Some(artifact_ref) {
            push_holder(diagnostics, format!("name pointer {} retains {artifact_ref}", pointer.name))?;
        }
    }
    if shelf::store_text_contains_ref(root, shelf::StoreDir("plans"), artifact_ref)? {
        push_holder(diagnostics, format!("upgrade plan retains {artifact_ref}"))?;
    }
    if shelf::store_text_contains_ref(root, shelf::StoreDir("receipts"), artifact_ref)? {
        push_holder(diagnostics, format!("upgrade receipt retains {artifact_ref}"))?;
    }
    Ok(())
}

/// Other ledger artifacts that structurally reference `artifact_ref`.
fn ledger_holders(ledger_root: &Path, artifact_ref: &str, diagnostics: &mut impl VecSink<String>) -> Result<()> {
    for entry in crate::journal::list_artifacts(ledger_root)? {
        if entry.artifact_ref == artifact_ref {
            continue;
        }
        let value = crate::journal::read_artifact(ledger_root, &entry.artifact_ref)?;
        if crate::codec::contains_structural_content_ref(&value, artifact_ref)? {
            push_holder(diagnostics, format!("ledger artifact {} retains {artifact_ref}", entry.artifact_ref))?;
        }
    }
    Ok(())
}

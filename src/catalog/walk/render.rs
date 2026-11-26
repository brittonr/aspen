//! Payload reads and redaction: the view item, receipt views, and the rendered public text text
//! filters match against.

use super::*;

type MoltenError = crate::error::Failure;

fn redacted(value: &IoValue, visibility: &VisibilityInput) -> Result<IoValue> {
    crate::secrets::redacted_value(value, visibility.redaction_profile_ref.as_deref())
}

/// The view of `full_ref`: a registry artifact with its payload when asked, else a ledger entry.
pub(super) fn view_item(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    full_ref: &str,
    input: &ViewInput,
) -> Result<Packed> {
    if let Ok(artifact) = crate::artifacts::read_artifact(registry_root, full_ref) {
        let summary = super::summaries::registry_entry(registry_root, ledger_root, artifact, &input.visibility)?;
        let content = registry_content(registry_root, full_ref, input)?;
        let view = molten_catalog_upgrades_core::catalog::view_value(
            &summary,
            &content,
            input.include_payload,
            input.redacted,
        );
        return Ok(view);
    }
    let Some(ledger_root) = ledger_root else {
        return Err(MoltenError::invalid_harness(format!(
            "catalog ref {full_ref} not found in registry and no ledger was supplied"
        )));
    };
    let value = crate::ledger::read_artifact(ledger_root, full_ref)?;
    let summary = super::summaries::ledger_entry(registry_root, full_ref, value.clone(), &input.visibility)?;
    let rendered = if input.redacted {
        redacted(&value, &input.visibility)?
    } else {
        value
    };
    Ok(molten_catalog_upgrades_core::catalog::view_value(
        &summary,
        &packed(&rendered)?,
        true,
        input.redacted,
    ))
}

fn registry_content(registry_root: &Path, full_ref: &str, input: &ViewInput) -> Result<Packed> {
    if !input.include_payload {
        return Ok(molten_preserves_core::build::record("none", Vec::new()));
    }
    let payload = crate::artifacts::read_payload(registry_root, full_ref)?;
    let payload = if input.redacted {
        redacted(&payload, &input.visibility)?
    } else {
        payload
    };
    packed(&payload)
}

/// The rendered summary, registry record and redacted payload (or redacted ledger value) of
/// `summary`, one per line.
pub(super) fn public_text(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    summary: &Summary,
    visibility: &VisibilityInput,
) -> Result<String> {
    let label = "catalog public text parts";
    let mut parts = Vec::new();
    let summary_text = crate::preserves_rail::to_text(&super::io(summary.value.clone())?)?;
    crate::bounded::push(&mut parts, summary_text, MAX_CATALOG_ITEMS, label)?;
    if let Ok(artifact) = crate::artifacts::read_artifact(registry_root, &summary.artifact_ref) {
        crate::bounded::push(&mut parts, crate::preserves_rail::to_text(&artifact.value)?, MAX_CATALOG_ITEMS, label)?;
        let payload = crate::artifacts::read_payload(registry_root, &summary.artifact_ref)?;
        let payload_text = crate::preserves_rail::to_text(&redacted(&payload, visibility)?)?;
        crate::bounded::push(&mut parts, payload_text, MAX_CATALOG_ITEMS, label)?;
    } else if let Some(ledger_root) = ledger_root
        && let Ok(value) = crate::ledger::read_artifact(ledger_root, &summary.artifact_ref)
    {
        let value_text = crate::preserves_rail::to_text(&redacted(&value, visibility)?)?;
        crate::bounded::push(&mut parts, value_text, MAX_CATALOG_ITEMS, label)?;
    }
    Ok(parts.join("\n"))
}

/// Pushes `value`, redacted, unless its rendered text mentions a hidden ref.
fn push_receipt_view(
    value: &IoValue,
    visibility: &VisibilityInput,
    items: &mut impl crate::bounded::VecSink<Packed>,
) -> Result<()> {
    let text = crate::preserves_rail::to_text(value)?;
    if molten_catalog_upgrades_core::catalog::mentions_hidden_ref(&text, visibility) {
        return Ok(());
    }
    crate::bounded::push(items, packed(&redacted(value, visibility)?)?, MAX_CATALOG_ITEMS, "catalog receipt items")
}

pub(super) fn append_registry_receipt_views(
    registry_root: &Path,
    subject_ref: &str,
    visibility: &VisibilityInput,
    items: &mut impl crate::bounded::VecSink<Packed>,
) -> Result<()> {
    for receipt in crate::artifacts::list_receipts(registry_root)? {
        let is_about_subject = receipt.subject_ref == subject_ref
            || crate::preserves_rail::contains_structural_content_ref(&receipt.value, subject_ref)?;
        if is_about_subject {
            push_receipt_view(&receipt.value, visibility, items)?;
        }
    }
    Ok(())
}

pub(super) fn append_ledger_receipt_views(
    ledger_root: &Path,
    subject_ref: &str,
    visibility: &VisibilityInput,
    items: &mut impl crate::bounded::VecSink<Packed>,
) -> Result<()> {
    let hidden = molten_catalog_upgrades_core::catalog::hidden_set(visibility);
    for entry in crate::ledger::list_artifacts(ledger_root)? {
        if hidden.contains(&entry.artifact_ref) {
            continue;
        }
        let value = crate::ledger::read_artifact(ledger_root, &entry.artifact_ref)?;
        let is_receipt = crate::ledger::artifact_kind(&value).contains("receipt");
        if is_receipt && crate::preserves_rail::contains_structural_content_ref(&value, subject_ref)? {
            push_receipt_view(&value, visibility, items)?;
        }
    }
    Ok(())
}

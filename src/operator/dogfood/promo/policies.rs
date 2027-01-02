use super::super::*;

pub(in super::super) const RELEASE_CAIRN_VALIDATION_LABEL: &str = "release-cairn-validation-v1";
pub(in super::super) const RELEASE_CAIRN_VALIDATION_SCHEMA: &str = "molten.operator.release-cairn-validation.v1";
pub(in super::super) const RELEASE_CAIRN_VALIDATION_ARITY: usize = 5;
/// The only mode the producer runs `cairn validate` in.
pub const RELEASE_CAIRN_STRICT_MODE: &str = "strict";
pub(in super::super) const MAX_CAIRN_DOCUMENTS: usize = 100_000;
pub(in super::super) const MAX_CAIRN_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

/// Output of one `cairn validate --root . --policy POLICY --strict` run in a candidate tree.
pub struct ReleaseCairnValidationInput<'a> {
    /// The validator's stdout receipt JSON.
    pub receipt_json: &'a [u8],
    /// Bytes of the policy file the run selected.
    pub policy_bytes: &'a [u8],
    /// The candidate tree the run validated.
    pub candidate_root: &'a cap_std::fs::Dir,
}

// r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
/// Binds a strict Cairn run to the policy it selected and to a BLAKE3 digest of every document it
/// validated (each spec plus each change artifact), read from the candidate tree.
///
/// Called only after a strict run exited successfully; promotion re-derives every binding.
pub fn release_cairn_validation_value(input: &ReleaseCairnValidationInput<'_>) -> Result<IoValue> {
    let text = std::str::from_utf8(input.receipt_json)
        .map_err(|error| Failure::invalid_harness(format!("Cairn receipt is not UTF-8: {error}")))?;
    let document = serde_json::from_str::<serde_json::Value>(text)
        .map_err(|error| Failure::invalid_harness(format!("Cairn receipt JSON: {error}")))?;
    let receipt = document.as_object().ok_or_else(|| Failure::invalid_harness("Cairn receipt is not a JSON object"))?;
    let paths = validated_document_paths(receipt)
        .ok_or_else(|| Failure::invalid_harness("Cairn receipt has no validated document inventory"))?;
    let mut documents = Vec::with_capacity(paths.len());
    for path in paths {
        let digest = candidate_document_ref(input.candidate_root, &path)?
            .ok_or_else(|| Failure::invalid_harness(format!("validated Cairn document {path} is not in the tree")))?;
        documents
            .push(crate::codec::record("document", vec![crate::codec::string(&path), crate::codec::string(&digest)]));
    }
    debug_assert!(documents.len() <= MAX_CAIRN_DOCUMENTS);
    debug_assert!(!text.is_empty());
    Ok(crate::codec::record(RELEASE_CAIRN_VALIDATION_LABEL, vec![
        crate::codec::string(RELEASE_CAIRN_VALIDATION_SCHEMA),
        crate::codec::record("mode", vec![crate::codec::string(RELEASE_CAIRN_STRICT_MODE)]),
        crate::codec::record("policy", vec![crate::codec::string(crate::codec::content_ref_from_bytes(
            input.policy_bytes,
        ))]),
        crate::codec::record("cairn-receipt", vec![crate::codec::string(text)]),
        crate::codec::record("documents", vec![crate::codec::sequence(documents)]),
    ]))
}

/// Normalized spec (`spec_substance`) and change artifact (`substance`) paths a receipt validated.
pub(in super::super) fn validated_document_paths(
    receipt: &serde_json::Map<String, serde_json::Value>,
) -> Option<Vec<String>> {
    let mut paths = std::collections::BTreeSet::new();
    for field in ["spec_substance", "substance"] {
        for entry in receipt.get(field)?.as_array()? {
            paths.insert(normalize_cairn_path(entry.get("path")?.as_str()?));
        }
    }
    (paths.len() <= MAX_CAIRN_DOCUMENTS).then(|| paths.into_iter().collect())
}

/// Content ref of one candidate document, or `None` when the tree does not hold it.
pub(in super::super) fn candidate_document_ref(root: &cap_std::fs::Dir, path: &str) -> Result<Option<String>> {
    let Ok(metadata) = root.metadata(path) else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.len() > MAX_CAIRN_DOCUMENT_BYTES {
        return Ok(None);
    }
    let bytes = root.read(path).map_err(Failure::from)?;
    Ok(Some(crate::codec::content_ref_from_bytes(&bytes)))
}

/// A decoded `release-cairn-validation-v1` binding.
pub(in super::super) struct CairnBinding {
    pub(in super::super) value: IoValue,
    pub(in super::super) mode: String,
    pub(in super::super) policy_ref: String,
    pub(in super::super) receipt_text: String,
    pub(in super::super) documents: std::collections::BTreeMap<String, String>,
}

pub(in super::super) fn decode_cairn_binding(
    receipt_bytes: &[u8],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Option<CairnBinding>> {
    if serde_json::from_slice::<serde_json::Value>(receipt_bytes).is_ok() {
        note(
            diagnostics,
            "cairn-validation-receipt-unbound: bare Cairn JSON binds no strict mode or content".to_string(),
        )?;
        return Ok(None);
    }
    let value = std::str::from_utf8(receipt_bytes).ok().and_then(|text| crate::codec::parse_text(text).ok());
    let binding = value.as_ref().and_then(|value| parse_cairn_binding(value).ok());
    if binding.is_none() {
        note(
            diagnostics,
            "cairn-validation-receipt-undecodable: not a release-cairn-validation-v1 binding".to_string(),
        )?;
    }
    Ok(binding)
}

pub(in super::super) fn parse_cairn_binding(value: &IoValue) -> Result<CairnBinding> {
    let fields = simple_record(value, RELEASE_CAIRN_VALIDATION_LABEL, RELEASE_CAIRN_VALIDATION_ARITY)?;
    require_schema(&fields[0], RELEASE_CAIRN_VALIDATION_SCHEMA, Context("release Cairn validation"))?;
    let documents_value = crate::codec::value_to_iovalue(&fields[4]);
    let entries = simple_record(&documents_value, "documents", 1)?[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness("expected Cairn document sequence"))?
        .iter()
        .map(|entry| {
            let entry = crate::codec::value_to_iovalue(entry);
            let pair = simple_record(&entry, "document", 2)?;
            Ok((required_string(&pair[0], "Cairn document path")?, required_ref(&pair[1], "Cairn document ref")?))
        })
        .collect::<Result<Vec<_>>>()?;
    let documents = entries.iter().cloned().collect::<std::collections::BTreeMap<_, _>>();
    if documents.len() != entries.len() {
        return Err(Failure::invalid_harness("duplicate Cairn document path"));
    }
    debug_assert!(documents.len() <= MAX_CAIRN_DOCUMENTS);
    debug_assert_eq!(documents.len(), entries.len());
    Ok(CairnBinding {
        value: value.clone(),
        mode: record_string(&fields[1], "mode")?,
        policy_ref: record_ref(&fields[2], "policy")?,
        receipt_text: record_string(&fields[3], "cairn-receipt")?,
        documents,
    })
}

/// The binding's documents must be exactly the receipt's validated documents, with the candidate's
/// current bytes, and its policy must be the one the receipt selected.
pub(in super::super) fn cairn_binding_diagnostics(
    binding: &CairnBinding,
    receipt: &serde_json::Map<String, serde_json::Value>,
    candidate_root: &cap_std::fs::Dir,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    if binding.mode != RELEASE_CAIRN_STRICT_MODE {
        note(diagnostics, format!("cairn-validation-receipt-not-strict: mode {}", binding.mode))?;
    }
    let selected_policy = receipt
        .get("policy_selection")
        .and_then(|selection| selection.get("blake3"))
        .and_then(serde_json::Value::as_str);
    if selected_policy.is_some_and(|hex| format!("blake3:{hex}") != binding.policy_ref) {
        note(diagnostics, "cairn-validation-receipt-policy-mismatch".to_string())?;
    }
    let validated = validated_document_paths(receipt).unwrap_or_default();
    if !validated.iter().eq(binding.documents.keys()) {
        note(diagnostics, "cairn-validation-receipt-document-inventory-mismatch".to_string())?;
    }
    let mut changed = Vec::with_capacity(binding.documents.len());
    for (path, digest) in &binding.documents {
        if candidate_document_ref(candidate_root, path)?.as_deref() != Some(digest.as_str()) {
            changed.push(path.as_str());
        }
    }
    if !changed.is_empty() {
        let shown = changed.iter().take(MAX_CAIRN_INVENTORY_DIAGNOSTICS).copied().collect::<Vec<_>>();
        note(
            diagnostics,
            format!(
                "cairn-validation-receipt-content-mismatch: {} documents differ: {}",
                changed.len(),
                shown.join(", ")
            ),
        )?;
    }
    debug_assert!(changed.len() <= binding.documents.len());
    debug_assert!(diagnostics.item_count() <= MAX_OPERATOR_DIAGNOSTICS);
    Ok(())
}

pub(in super::super) fn cairn_inventory_diagnostics(
    receipt: &serde_json::Map<String, serde_json::Value>,
    candidate_spec_paths: &[String],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    let Some(entries) = receipt.get("spec_substance").and_then(serde_json::Value::as_array) else {
        return note(diagnostics, "cairn-validation-receipt-malformed: missing spec_substance inventory".to_string());
    };
    let mut validated = std::collections::BTreeSet::new();
    for entry in entries {
        let Some(path) = entry.get("path").and_then(serde_json::Value::as_str) else {
            return note(
                diagnostics,
                "cairn-validation-receipt-malformed: spec_substance entry without path".to_string(),
            );
        };
        validated.insert(normalize_cairn_path(path));
    }
    let declared = receipt.get("specs_validated").and_then(serde_json::Value::as_u64);
    if entries.is_empty() || declared != u64::try_from(entries.len()).ok() {
        note(
            diagnostics,
            format!(
                "cairn-validation-receipt-malformed: specs_validated {declared:?} does not match {} validated specs",
                entries.len()
            ),
        )?;
    }
    let candidate = candidate_spec_paths
        .iter()
        .map(|path| normalize_cairn_path(path))
        .collect::<std::collections::BTreeSet<_>>();
    if candidate.is_empty() {
        note(diagnostics, "cairn-validation-receipt-subject-mismatch: candidate has no Cairn specs".to_string())?;
    }
    let unvalidated =
        candidate.difference(&validated).take(MAX_CAIRN_INVENTORY_DIAGNOSTICS).cloned().collect::<Vec<_>>();
    let foreign = validated.difference(&candidate).take(MAX_CAIRN_INVENTORY_DIAGNOSTICS).cloned().collect::<Vec<_>>();
    if !unvalidated.is_empty() {
        note(
            diagnostics,
            format!(
                "cairn-validation-receipt-subject-mismatch: candidate specs not validated: {}",
                unvalidated.join(", ")
            ),
        )?;
    }
    if !foreign.is_empty() {
        note(
            diagnostics,
            format!(
                "cairn-validation-receipt-subject-mismatch: validated specs absent from candidate: {}",
                foreign.join(", ")
            ),
        )?;
    }
    debug_assert!(unvalidated.len() <= MAX_CAIRN_INVENTORY_DIAGNOSTICS);
    debug_assert!(foreign.len() <= MAX_CAIRN_INVENTORY_DIAGNOSTICS);
    Ok(())
}

pub(in super::super) fn normalize_cairn_path(path: &str) -> String {
    path.strip_prefix("./").unwrap_or(path).to_string()
}

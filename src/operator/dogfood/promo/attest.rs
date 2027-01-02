use super::super::*;

/// Octet source-gate consumer that release promotion validates its gate receipt against.
pub const RELEASE_PROMOTION_OCTET_CONSUMER: &str = "release-promotion";
pub(in super::super) const CAIRN_MACHINE_OUTCOME_SCHEMA: &str = "cairn.cli-machine.v1";
pub(in super::super) const CAIRN_VALIDATE_COMMAND: &str = "validate";
pub(in super::super) const CAIRN_RECEIPT_HASH_FIELD: &str = "receipt_hash";
/// `cairn validate` attaches the store resolution after hashing, so it is outside `receipt_hash`.
pub(in super::super) const CAIRN_RESOLUTION_FIELD: &str = "resolution";
pub(in super::super) const CAIRN_REQUIRED_EMPTY_FIELDS: &[&str] =
    &["issues", "change_issues", "spec_issues", "findings"];
pub(in super::super) const CAIRN_OPTIONAL_EMPTY_FIELDS: &[&str] = &[
    "spec_findings",
    "substance_issues",
    "substance_findings",
    "cross_repo_evidence_issues",
    "profile_issues",
];
pub(in super::super) const CAIRN_HASH_HEX_LENGTH: usize = 64;
pub(in super::super) const MAX_CAIRN_INVENTORY_DIAGNOSTICS: usize = 8;
pub(in super::super) const PROMOTION_RECEIPT_DIAGNOSTICS: &str = "release promotion receipt diagnostics";

/// Verified Octet gate evidence for one promotion candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasePromotionOctetEvidence {
    /// Canonical ref of the decoded gate receipt, or of the rejected input bytes.
    pub receipt_ref: String,
    /// Ref of the `octet-source-gate-validation-v1` value for the release-promotion consumer.
    pub validation_ref: String,
    /// Source closure recomputed over the candidate tree, when the object corpus decoded.
    pub source_closure_ref: Option<String>,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

/// Verified strict Cairn validation evidence for one promotion candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasePromotionCairnEvidence {
    /// Canonical ref of the decoded `release-cairn-validation-v1` binding, or of the rejected
    /// bytes.
    pub receipt_ref: String,
    /// The producer's `receipt_hash`, recomputed and required for a pass.
    pub declared_receipt_hash: Option<String>,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

/// Candidate source the promotion receipts must bind.
#[derive(Debug, Clone, Copy)]
pub struct ReleasePromotionCandidate<'a> {
    /// The candidate source tree (the promotion command's working directory).
    pub root: &'a cap_std::fs::Dir,
    /// Candidate tree `spec.md` paths, relative to its root, that the Cairn run must cover exactly.
    pub spec_paths: &'a [String],
}

pub(in super::super) fn note(diagnostics: &mut impl crate::bounded::VecSink<String>, message: String) -> Result<()> {
    ensure_count_at_most(
        diagnostics.item_count().saturating_add(1),
        CountCap(MAX_OPERATOR_DIAGNOSTICS),
        PROMOTION_RECEIPT_DIAGNOSTICS,
    )?;
    diagnostics.push_item(message);
    Ok(())
}

pub(in super::super) fn decode_octet_receipt(
    receipt_bytes: &[u8],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Option<IoValue>> {
    let decoded = match std::str::from_utf8(receipt_bytes) {
        Ok(text) => crate::codec::parse_text(text).map_err(|error| error.to_string()),
        Err(error) => Err(format!("not UTF-8 Preserves text: {error}")),
    };
    match decoded {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            note(diagnostics, format!("octet-gate-receipt-undecodable: {error}"))?;
            Ok(None)
        }
    }
}

// r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
// r[impl molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity]
/// Decodes an Octet gate receipt, validates it as release-promotion source-gate evidence, and
/// recomputes its source fingerprint over the candidate tree from `object_corpus_bytes`.
///
/// Placeholder text, any value that is not a strict passing `octet-gate-receipt-v1` for the Octet
/// configuration of `candidate_root`'s own root `Cargo.toml` and `dylint.toml`, and a receipt whose
/// gated source closure differs from the candidate's are denied; the decoded receipt never grants
/// promotion by itself. The promoting executable's built configuration plays no part, so a
/// `molten` built from other root manifests still admits a correct receipt for the candidate.
pub fn verify_release_promotion_octet_receipt(
    receipt_bytes: &[u8],
    object_corpus_bytes: &[u8],
    subject_ref: &str,
    candidate_root: &cap_std::fs::Dir,
) -> Result<ReleasePromotionOctetEvidence> {
    let mut diagnostics = Vec::new();
    let decoded = decode_octet_receipt(receipt_bytes, &mut diagnostics)?;
    let receipt_ref = match decoded.as_ref() {
        Some(value) => crate::codec::canonical_hash(value)?,
        None => crate::codec::content_ref_from_bytes(receipt_bytes),
    };
    let closure = decoded
        .as_ref()
        .map(|value| crate::quality::verify_source_digest(value, object_corpus_bytes, candidate_root))
        .transpose()?;
    let validation = crate::quality::verify_candidate_lint_check(
        &crate::quality::SourceCheckValidationInput {
            consumer: RELEASE_PROMOTION_OCTET_CONSUMER.to_string(),
            subject_ref: subject_ref.to_string(),
            receipt_value: decoded,
            source_scope: Vec::new(),
        },
        candidate_root,
    )?;
    if validation.decision != "pass" {
        for diagnostic in &validation.diagnostics {
            note(&mut diagnostics, format!("octet-gate-receipt-denied: {diagnostic}"))?;
        }
        if validation.diagnostics.is_empty() {
            note(&mut diagnostics, format!("octet-gate-receipt-denied: validation decision {}", validation.decision))?;
        }
    }
    for diagnostic in closure.iter().flat_map(|closure| &closure.diagnostics) {
        note(&mut diagnostics, diagnostic.clone())?;
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!validation.validation_ref.is_empty());
    Ok(ReleasePromotionOctetEvidence {
        receipt_ref,
        validation_ref: validation.validation_ref,
        source_closure_ref: closure.and_then(|closure| closure.source_closure_ref),
        decision: decision.to_string(),
        diagnostics,
    })
}

// r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
/// Verifies a `release-cairn-validation-v1` binding against the candidate.
///
/// The embedded `cairn validate` receipt (bare or in a `cairn.cli-machine.v1` outcome) must be a
/// clean validation with a matching `receipt_hash` over exactly the candidate's spec inventory, the
/// binding must record strict mode, and every validated document digest must match the candidate's
/// current bytes, so a receipt from another tree with the same spec paths is denied.
pub fn verify_release_promotion_cairn_receipt(
    receipt_bytes: &[u8],
    candidate: &ReleasePromotionCandidate<'_>,
) -> Result<ReleasePromotionCairnEvidence> {
    let mut diagnostics = Vec::new();
    let binding = decode_cairn_binding(receipt_bytes, &mut diagnostics)?;
    let receipt_ref = match binding.as_ref() {
        Some(binding) => crate::codec::canonical_hash(&binding.value)?,
        None => crate::codec::content_ref_from_bytes(receipt_bytes),
    };
    let mut declared_receipt_hash = None;
    if let Some(binding) = binding.as_ref() {
        match serde_json::from_str::<serde_json::Value>(&binding.receipt_text) {
            Ok(document) => {
                declared_receipt_hash = cairn_receipt_diagnostics(&document, candidate.spec_paths, &mut diagnostics)?;
                if let Some(receipt) = cairn_validation_receipt(&document, &mut Vec::new())? {
                    cairn_binding_diagnostics(binding, receipt, candidate.root, &mut diagnostics)?;
                }
            }
            Err(error) => note(&mut diagnostics, format!("cairn-validation-receipt-undecodable: {error}"))?,
        }
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(matches!(decision, "pass" | "deny"));
    Ok(ReleasePromotionCairnEvidence {
        receipt_ref,
        declared_receipt_hash,
        decision: decision.to_string(),
        diagnostics,
    })
}

pub(in super::super) fn cairn_receipt_diagnostics(
    document: &serde_json::Value,
    candidate_spec_paths: &[String],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Option<String>> {
    let Some(receipt) = cairn_validation_receipt(document, diagnostics)? else {
        return Ok(None);
    };
    if receipt.get("valid") != Some(&serde_json::Value::Bool(true)) {
        note(diagnostics, "cairn-validation-receipt-not-valid: validation did not report valid=true".to_string())?;
    }
    for field in CAIRN_REQUIRED_EMPTY_FIELDS {
        match receipt.get(*field).and_then(serde_json::Value::as_array) {
            Some(items) if items.is_empty() => {}
            Some(items) => {
                note(diagnostics, format!("cairn-validation-receipt-issues: {field} has {} entries", items.len()))?
            }
            None => note(diagnostics, format!("cairn-validation-receipt-malformed: missing {field} array"))?,
        }
    }
    for field in CAIRN_OPTIONAL_EMPTY_FIELDS {
        match receipt.get(*field) {
            None => {}
            Some(serde_json::Value::Array(items)) if items.is_empty() => {}
            Some(_) => note(diagnostics, format!("cairn-validation-receipt-issues: {field} is not empty"))?,
        }
    }
    if receipt
        .get("policy")
        .and_then(serde_json::Value::as_str)
        .is_none_or(|policy| policy.trim().is_empty())
    {
        note(diagnostics, "cairn-validation-receipt-malformed: missing policy".to_string())?;
    }
    debug_assert!(!CAIRN_REQUIRED_EMPTY_FIELDS.is_empty());
    debug_assert!(diagnostics.item_count() <= MAX_OPERATOR_DIAGNOSTICS);
    cairn_inventory_diagnostics(receipt, candidate_spec_paths, diagnostics)?;
    cairn_receipt_hash_diagnostics(receipt, diagnostics)
}

pub(in super::super) fn cairn_validation_receipt<'a>(
    document: &'a serde_json::Value,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Option<&'a serde_json::Map<String, serde_json::Value>>> {
    let Some(object) = document.as_object() else {
        note(diagnostics, "cairn-validation-receipt-malformed: receipt is not a JSON object".to_string())?;
        return Ok(None);
    };
    let Some(schema) = object.get("schema_version") else {
        return Ok(Some(object));
    };
    if schema.as_str() != Some(CAIRN_MACHINE_OUTCOME_SCHEMA) {
        note(
            diagnostics,
            format!("cairn-validation-receipt-malformed: unsupported machine outcome schema {schema}"),
        )?;
        return Ok(None);
    }
    let is_validate_success = object.get("command").and_then(serde_json::Value::as_str) == Some(CAIRN_VALIDATE_COMMAND)
        && object.get("ok") == Some(&serde_json::Value::Bool(true))
        && object.get("exit_class").and_then(serde_json::Value::as_str) == Some("success");
    if !is_validate_success {
        note(
            diagnostics,
            "cairn-validation-receipt-not-valid: machine outcome is not a successful validate".to_string(),
        )?;
    }
    let result = object.get("result").and_then(serde_json::Value::as_object);
    if result.is_none() {
        note(diagnostics, "cairn-validation-receipt-malformed: machine outcome has no result object".to_string())?;
    }
    debug_assert_eq!(schema.as_str(), Some(CAIRN_MACHINE_OUTCOME_SCHEMA));
    debug_assert!(diagnostics.item_count() <= MAX_OPERATOR_DIAGNOSTICS);
    Ok(result)
}

/// The producer's `receipt_hash` is required and recomputed.
pub(in super::super) fn cairn_receipt_hash_diagnostics(
    receipt: &serde_json::Map<String, serde_json::Value>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Option<String>> {
    let Some(declared) = receipt.get(CAIRN_RECEIPT_HASH_FIELD).and_then(serde_json::Value::as_str) else {
        note(
            diagnostics,
            "cairn-validation-receipt-missing-hash: receipt_hash is absent or not a string".to_string(),
        )?;
        return Ok(None);
    };
    let is_hex = declared.len() == CAIRN_HASH_HEX_LENGTH
        && declared.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !is_hex {
        note(
            diagnostics,
            "cairn-validation-receipt-malformed: receipt_hash is not lowercase BLAKE3 hex".to_string(),
        )?;
        return Ok(Some(declared.to_string()));
    }
    let mut hashed = receipt.clone();
    hashed.remove(CAIRN_RECEIPT_HASH_FIELD);
    hashed.remove(CAIRN_RESOLUTION_FIELD);
    let computed = digest::canonical_json_hash(&serde_json::Value::Object(hashed));
    debug_assert_eq!(declared.len(), CAIRN_HASH_HEX_LENGTH);
    debug_assert_eq!(computed.len(), CAIRN_HASH_HEX_LENGTH);
    if computed != declared {
        note(
            diagnostics,
            format!("cairn-validation-receipt-hash-mismatch: declared {declared} recomputed {computed}"),
        )?;
    }
    Ok(Some(declared.to_string()))
}

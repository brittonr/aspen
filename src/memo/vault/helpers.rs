use super::super::*;

pub(in super::super) struct RefSink {
    pub(in super::super) refs: Vec<String>,
}

impl RefSink {
    pub(in super::super) fn new(seed_refs: &[String]) -> Self {
        Self {
            refs: seed_refs.to_vec(),
        }
    }

    pub(in super::super) fn push(&mut self, reference: &str) -> Result<()> {
        push_bounded(&mut self.refs, reference.to_string(), MAX_EVAL_CACHE_SCAN_ENTRIES, "eval cache receipt refs")
    }

    pub(in super::super) fn push_all(&mut self, references: &[String]) -> Result<()> {
        for reference in references {
            self.push(reference)?;
        }
        Ok(())
    }

    pub(in super::super) fn finish(self) -> Vec<String> {
        self.refs
    }
}

pub(in super::super) fn invalidate_refs(
    input: &InvalidateInput,
    invalidated_key_refs: &[String],
    run: &InvalRun,
) -> Result<Vec<String>> {
    let mut sink = RefSink::new(invalidated_key_refs);
    if let Some(requester_ref) = input.retention_evidence.requester_ref.as_ref() {
        sink.push(requester_ref)?;
    }
    sink.push_all(&input.retention_evidence.policy_refs)?;
    sink.push_all(&input.retention_evidence.authority_refs)?;
    sink.push_all(&input.retention_evidence.evidence_refs)?;
    sink.push_all(&input.retention_evidence.retained_refs)?;
    sink.push_all(&input.retention_evidence.remote_peer_refs)?;
    sink.push_all(&input.retention_evidence.remote_refs)?;
    sink.push_all(&input.retention_evidence.reference_index_refs)?;
    sink.push_all(&input.retention_evidence.remote_gc_refs)?;
    sink.push_all(&input.retention_evidence.remote_clearance_refs)?;
    sink.push_all(&run.admission_refs)?;
    sink.push_all(&run.receipts)?;
    sink.push_all(&run.gates)?;
    Ok(sink.finish())
}

pub fn schema_fingerprint_key_input(input: &SchemaFingerprintKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.normalized_shape_ref, crate::codec::FieldLabel("schema fingerprint shape ref"))?;
    Ok(KeyInput {
        operation: "schema-fingerprint".to_string(),
        version: "v1".to_string(),
        input_ref: input.normalized_shape_ref.to_string(),
        dependency_closure_hash: canonical_hash(&record("eval-cache-empty-closure", Vec::new()))?,
        dependency_refs: Vec::new(),
        schema_refs: vec![input.normalized_shape_ref.to_string()],
        handler_profile_ref: None,
        policy_refs: input.policy_refs.to_vec(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.tool_ref.to_string(),
        tool_version: input.tool_version.to_string(),
        assumption_refs: Vec::new(),
        ..KeyInput::default()
    })
}

pub fn schema_compatibility_key_input(input: &SchemaCompatibilityKeyInput<'_>) -> Result<KeyInput> {
    let mut dependencies = vec![
        input.expected_identity_ref.to_string(),
        input.actual_identity_ref.to_string(),
    ];
    if let Some(alias_ref) = input.alias_ref {
        validate_ref(alias_ref, crate::codec::FieldLabel("schema compatibility alias ref"))?;
        dependencies.push(alias_ref.to_string());
    }
    if let Some(migration_ref) = input.migration_ref {
        validate_ref(migration_ref, crate::codec::FieldLabel("schema compatibility migration ref"))?;
        dependencies.push(migration_ref.to_string());
    }
    dependencies.sort();
    let closure_hash = canonical_hash(&record("eval-cache-schema-compat-closure", vec![refs_sequence(&dependencies)]))?;
    let input_ref = canonical_hash(&record("eval-cache-schema-compat-input", vec![
        string(input.expected_identity_ref),
        string(input.actual_identity_ref),
        optional_ref_value(input.alias_ref),
        optional_ref_value(input.migration_ref),
    ]))?;
    debug_assert!(dependencies.len() >= 2);
    debug_assert!(!closure_hash.is_empty());
    Ok(KeyInput {
        operation: "schema-compat".to_string(),
        version: "v1".to_string(),
        input_ref,
        dependency_closure_hash: closure_hash,
        dependency_refs: dependencies.clone(),
        schema_refs: dependencies,
        handler_profile_ref: None,
        policy_refs: input.policy_refs.to_vec(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.tool_ref.to_string(),
        tool_version: input.tool_version.to_string(),
        assumption_refs: Vec::new(),
        compatibility_refs: [input.alias_ref, input.migration_ref].into_iter().flatten().map(str::to_string).collect(),
        ..KeyInput::default()
    })
}

pub fn wasm_inspection_key_placeholder(input: &WasmInspectionKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.module_artifact_ref, crate::codec::FieldLabel("wasm module artifact ref"))?;
    let dependency_closure_hash =
        canonical_hash(&record("eval-cache-wasm-closure", vec![string(input.module_artifact_ref)]))?;
    debug_assert!(!input.module_artifact_ref.is_empty());
    debug_assert!(!dependency_closure_hash.is_empty());
    Ok(KeyInput {
        operation: "wasm-inspection".to_string(),
        version: "v1".to_string(),
        input_ref: input.module_artifact_ref.to_string(),
        dependency_closure_hash,
        dependency_refs: vec![input.module_artifact_ref.to_string()],
        handler_profile_ref: None,
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.inspector_ref.to_string(),
        tool_version: input.inspector_version.to_string(),
        assumption_refs: Vec::new(),
        artifact_refs: vec![input.module_artifact_ref.to_string()],
        ..KeyInput::default()
    })
}

pub fn transcript_run_key_placeholder(input: &TranscriptRunKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.transcript_ref, crate::codec::FieldLabel("transcript ref"))?;
    validate_ref(input.handler_profile_ref, crate::codec::FieldLabel("handler profile ref"))?;
    debug_assert!(!input.transcript_ref.is_empty());
    debug_assert!(!input.handler_profile_ref.is_empty());
    Ok(KeyInput {
        operation: "transcript-run".to_string(),
        version: "v1".to_string(),
        input_ref: input.transcript_ref.to_string(),
        dependency_closure_hash: input.closure_hash.to_string(),
        dependency_refs: input.dependency_refs.to_vec(),
        handler_profile_ref: Some(input.handler_profile_ref.to_string()),
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.harness_ref.to_string(),
        tool_version: input.harness_version.to_string(),
        assumption_refs: Vec::new(),
        artifact_refs: vec![input.transcript_ref.to_string()],
        ..KeyInput::default()
    })
}

pub(in super::super) struct TombstoneHit<'a> {
    pub(in super::super) key_ref: &'a str,
    pub(in super::super) reason: &'a str,
}

pub(in super::super) fn denied_tombstone(root: &Path, hit: TombstoneHit<'_>) -> Result<Failure> {
    let receipt = store_and_return_receipt(root, &ReceiptValueInput {
        operation: "miss",
        decision: "deny",
        key_ref: Some(hit.key_ref),
        value_ref: None,
        refs: &[hit.key_ref.to_string()],
        diagnostics: &[format!("cache key tombstoned: {}", hit.reason)],
        checks: &[("cache-miss", "pass"), ("tombstone", "pass")],
    })?;
    Ok(Failure::invalid_harness(format!(
        "eval cache miss: key {} tombstoned ({})",
        hit.key_ref,
        parse_receipt(&receipt)?.receipt_ref
    )))
}

pub(in super::super) fn denied_missing(root: &Path, key_ref: &str) -> Result<Failure> {
    let receipt = store_and_return_receipt(root, &ReceiptValueInput {
        operation: "miss",
        decision: "deny",
        key_ref: Some(key_ref),
        value_ref: None,
        refs: &[key_ref.to_string()],
        diagnostics: &["cache key not found".to_string()],
        checks: &[("cache-miss", "pass")],
    })?;
    Ok(Failure::invalid_harness(format!(
        "eval cache miss: key {key_ref} not found ({})",
        parse_receipt(&receipt)?.receipt_ref
    )))
}

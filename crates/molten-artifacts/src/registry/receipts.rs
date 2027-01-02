use super::super::*;

pub fn read_receipt_with_root(root: &CapabilityArtifactRoot, receipt_ref: &str) -> Result<ArtifactReceipt> {
    validate_ref(receipt_ref, lbl("artifact receipt ref"))?;
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let receipts = read_txn.open_table(INDEX_RECEIPTS).map_err(index_error)?;
    let Some(bytes) = receipts.get(receipt_ref).map_err(index_error)? else {
        return Err(Failure::invalid_harness(format!("artifact receipt {receipt_ref} not found")));
    };
    let value = parse_canonical_bytes(bytes.value())?;
    parse_artifact_receipt(&value)
}

pub fn list_attestations(root: &Path) -> Result<Vec<ArtifactReceipt>> {
    let root = open_capability_artifact_root(root)?;
    list_attestations_with_root(&root)
}

pub fn list_attestations_with_root(root: &CapabilityArtifactRoot) -> Result<Vec<ArtifactReceipt>> {
    let mut receipts = Vec::new();
    for value in receipt_values(root)? {
        push_bounded(
            &mut receipts,
            parse_artifact_receipt(&value)?,
            MAX_ARTIFACT_RECEIPTS,
            "artifact registry receipts",
        )?;
    }
    receipts.sort_by(|left, right| left.receipt_ref.cmp(&right.receipt_ref));
    Ok(receipts)
}

pub fn parse_artifact_receipt(value: &IoValue) -> Result<ArtifactReceipt> {
    let fields = value
        .collect_simple_record("artifact-receipt-v1", Some(8))
        .ok_or_else(|| Failure::invalid_harness("expected <artifact-receipt-v1 ...>"))?;
    require_schema(&fields[0], molten_preserves_shell::ARTIFACT_RECEIPT_SCHEMA, lbl("artifact receipt"))?;
    let checks = parse_checks(&fields[7])?;
    if checks.is_empty() {
        return Err(Failure::invalid_harness("artifact receipt missing checks"));
    }
    Ok(ArtifactReceipt {
        receipt_ref: canonical_hash(value)?,
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        subject_ref: record_ref(&fields[3], "subject")?,
        name: record_optional_string(&fields[4], "name")?,
        value: value.clone(),
    })
}

pub(in super::super) fn store_artifact_in_tx(
    write_txn: &redb::WriteTransaction,
    artifact: &ArtifactRecord,
    payload_bytes: &[u8],
) -> Result<()> {
    {
        let artifact_bytes = canonical_bytes(&artifact.value)?;
        let mut artifacts = write_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
        artifacts.insert(artifact.artifact_ref.as_str(), artifact_bytes.as_slice()).map_err(index_error)?;
    }
    if matches!(artifact.payload, ArtifactPayloadRef::Inline { .. }) {
        let mut payloads = write_txn.open_table(INDEX_PAYLOADS).map_err(index_error)?;
        payloads.insert(artifact.artifact_ref.as_str(), payload_bytes).map_err(index_error)?;
    }
    store_derived_indexes_in_tx(write_txn, artifact)
}

pub(in super::super) fn store_derived_indexes_in_tx(
    write_txn: &redb::WriteTransaction,
    artifact: &ArtifactRecord,
) -> Result<()> {
    {
        let deps_value = refs_value(&artifact.dependency_refs);
        let mut deps = write_txn.open_table(INDEX_DEPS).map_err(index_error)?;
        deps.insert(artifact.artifact_ref.as_str(), canonical_bytes(&deps_value)?.as_slice())
            .map_err(index_error)?;
    }
    for dependency_ref in &artifact.dependency_refs {
        let mut existing = {
            let reverse = write_txn.open_table(INDEX_REVERSE).map_err(index_error)?;
            if let Some(bytes) = reverse.get(dependency_ref.as_str()).map_err(index_error)? {
                parse_refs_value(&parse_canonical_bytes(bytes.value())?, "reverse")?
            } else {
                Vec::new()
            }
        };
        if !existing.iter().any(|value| value == &artifact.artifact_ref) {
            push_bounded(
                &mut existing,
                artifact.artifact_ref.clone(),
                MAX_ARTIFACT_REF_LIST,
                "artifact reverse dependency refs",
            )?;
            existing.sort();
        }
        let mut reverse = write_txn.open_table(INDEX_REVERSE).map_err(index_error)?;
        reverse
            .insert(dependency_ref.as_str(), canonical_bytes(&refs_value(&existing))?.as_slice())
            .map_err(index_error)?;
    }
    let artifact_ref = &artifact.artifact_ref;
    let idx = |table, index_name, indexed_ref| {
        insert_str_index(write_txn, table, StrIndexEntry {
            index_name,
            indexed_ref,
            artifact_ref,
        })
    };
    idx(INDEX_KIND, "kind", &artifact.kind)?;
    for schema_ref in &artifact.schema_refs {
        idx(INDEX_SCHEMA, "schema", schema_ref)?;
    }
    if let Some(effect_manifest_ref) = artifact.effect_manifest_ref.as_ref() {
        idx(INDEX_EFFECT, "effect", effect_manifest_ref)?;
    }
    for policy_ref in &artifact.policy_refs {
        idx(INDEX_POLICY, "policy", policy_ref)?;
    }
    for evidence_ref in &artifact.evidence_refs {
        idx(INDEX_EVIDENCE, "evidence", evidence_ref)?;
    }
    debug_assert!(!artifact.artifact_ref.is_empty());
    debug_assert!(!artifact.kind.is_empty());
    Ok(())
}

pub(in super::super) fn insert_str_index(
    write_txn: &redb::WriteTransaction,
    table_definition: TableDef<&str, &str>,
    entry: StrIndexEntry<'_>,
) -> Result<()> {
    let key = canonical_hash(&record("artifact-semantic-index-key", vec![
        string(entry.index_name),
        string(entry.indexed_ref),
        string(entry.artifact_ref),
    ]))?;
    let mut table = write_txn.open_table(table_definition).map_err(index_error)?;
    table.insert(key.as_str(), entry.artifact_ref).map_err(index_error)?;
    Ok(())
}

pub(in super::super) fn missing_dependencies(
    root: &CapabilityArtifactRoot,
    dependency_refs: &[String],
) -> Result<Vec<String>> {
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let artifacts = read_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
    let mut missing = Vec::new();
    for dependency_ref in dependency_refs {
        if artifacts.get(dependency_ref.as_str()).map_err(index_error)?.is_none() {
            push_bounded(&mut missing, dependency_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact missing dependencies")?;
        }
    }
    Ok(missing)
}

pub(in super::super) fn compute_closure_refs(
    root: &CapabilityArtifactRoot,
    roots: &[String],
) -> Result<(Vec<String>, Vec<String>)> {
    validate_refs(roots, "artifact closure root ref")?;
    let db = ensure_index_tables(root)?;
    let mut closure = std::collections::BTreeSet::new();
    let mut missing = std::collections::BTreeSet::new();
    ensure_count_at_most(
        CountLimit {
            count: roots.len(),
            maximum: MAX_ARTIFACT_REF_LIST,
        },
        "artifact closure roots",
    )?;
    let mut stack = roots.to_vec();
    while let Some(current) = stack.pop() {
        if closure.contains(&current) || missing.contains(&current) {
            continue;
        }
        let deps = {
            let read_txn = db.begin_read().map_err(index_error)?;
            let artifacts = read_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
            if artifacts.get(current.as_str()).map_err(index_error)?.is_none() {
                checked_count_sum(
                    SumLimit {
                        left: missing.len(),
                        right: 1,
                        maximum: MAX_ARTIFACT_REF_LIST,
                    },
                    "artifact closure missing refs",
                )?;
                missing.insert(current.clone());
                Vec::new()
            } else {
                let deps = read_txn.open_table(INDEX_DEPS).map_err(index_error)?;
                if let Some(bytes) = deps.get(current.as_str()).map_err(index_error)? {
                    parse_refs_value(&parse_canonical_bytes(bytes.value())?, "dependencies")?
                } else {
                    Vec::new()
                }
            }
        };
        if !missing.contains(&current) {
            checked_count_sum(
                SumLimit {
                    left: closure.len(),
                    right: 1,
                    maximum: MAX_ARTIFACT_REF_LIST,
                },
                "artifact closure refs",
            )?;
            closure.insert(current);
        }
        for dependency in deps {
            push_bounded(&mut stack, dependency, MAX_ARTIFACT_REF_LIST, "artifact closure traversal stack")?;
        }
    }
    debug_assert!(stack.is_empty());
    debug_assert!(closure.is_disjoint(&missing));
    Ok((closure.into_iter().collect(), missing.into_iter().collect()))
}

pub(in super::super) struct ArtifactReceiptValueInput<'a> {
    pub(in super::super) operation: &'a str,
    pub(in super::super) decision: &'a str,
    pub(in super::super) subject_ref: &'a str,
    pub(in super::super) name: Option<&'a str>,
    pub(in super::super) refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
    pub(in super::super) checks: &'a [(&'a str, &'a str)],
}

pub(in super::super) struct NamePointerValueInput<'a> {
    pub(in super::super) pointer_kind: &'a str,
    pub(in super::super) name: &'a str,
    pub(in super::super) artifact_ref: &'a str,
    pub(in super::super) previous_ref: Option<&'a str>,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) receipt_ref: &'a str,
}

pub(in super::super) fn artifact_receipt_value(input: &ArtifactReceiptValueInput<'_>) -> Result<IoValue> {
    validate_non_empty(input.operation, lbl("artifact receipt operation"))?;
    if !matches!(input.decision, "pass" | "deny") {
        return Err(Failure::invalid_harness(format!("unsupported artifact receipt decision {}", input.decision)));
    }
    validate_ref(input.subject_ref, lbl("artifact receipt subject ref"))?;
    validate_refs(input.refs, "artifact receipt ref")?;
    Ok(record("artifact-receipt-v1", vec![
        string(molten_preserves_shell::ARTIFACT_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("subject", vec![string(input.subject_ref)]),
        record("name", vec![optional_string_value(input.name)]),
        record("refs", vec![refs_sequence(input.refs)]),
        record("diagnostics", vec![sequence(input.diagnostics.iter().map(string).collect())]),
        checks_value_from_pairs(input.checks),
    ]))
}

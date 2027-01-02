use super::super::*;

pub(in super::super) fn dependency_edge_value(input: DependencyEdgeInput<'_>) -> Result<IoValue> {
    let DependencyEdgeInput {
        source_ref,
        target_ref,
        target_kind,
        relation,
        required,
        scope,
        evidence_refs,
    } = input;
    validate_ref(source_ref, molten_preserves_shell::FieldLabel("artifact dependency edge source ref"))?;
    validate_ref(target_ref, molten_preserves_shell::FieldLabel("artifact dependency edge target ref"))?;
    validate_dependency_label(target_kind, molten_preserves_shell::FieldLabel("artifact dependency edge target kind"))?;
    validate_dependency_label(relation, molten_preserves_shell::FieldLabel("artifact dependency edge relation"))?;
    validate_dependency_label(scope, molten_preserves_shell::FieldLabel("artifact dependency edge scope"))?;
    validate_refs(evidence_refs, "artifact dependency edge evidence ref")?;
    debug_assert!(!source_ref.is_empty());
    debug_assert!(!target_ref.is_empty());
    Ok(record("artifact-dependency-edge-v1", vec![
        string(molten_preserves_shell::ARTIFACT_DEPENDENCY_EDGE_SCHEMA),
        record("source", vec![string(source_ref)]),
        record("target", vec![string(target_ref)]),
        record("target-kind", vec![string(target_kind)]),
        record("relation", vec![string(relation)]),
        record("required", vec![bool_value(required)]),
        record("scope", vec![string(scope)]),
        record("evidence", vec![refs_sequence(evidence_refs)]),
        checks_value(&["direct-edge", "content-ref-target", "planning-evidence-only"]),
    ]))
}

pub(in super::super) fn parse_dependency_edge_value(value: &IoValue) -> Result<ArtifactDependencyEdge> {
    let fields = value
        .collect_simple_record("artifact-dependency-edge-v1", Some(9))
        .ok_or_else(|| Failure::invalid_harness("expected <artifact-dependency-edge-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_shell::ARTIFACT_DEPENDENCY_EDGE_SCHEMA,
        molten_preserves_shell::FieldLabel("artifact dependency edge"),
    )?;
    let checks = parse_checks(&fields[8])?;
    require_check(&checks, "direct-edge", molten_preserves_shell::FieldLabel("artifact dependency edge"))?;
    let required_value = value_to_iovalue(&fields[5]);
    let required_record = simple_record(&required_value, "required", 1)?;
    let is_required = required_record[0]
        .as_boolean()
        .ok_or_else(|| Failure::invalid_harness("artifact dependency edge required must be bool"))?;
    debug_assert!(checks.iter().any(|check| check == "direct-edge"));
    debug_assert!(!checks.is_empty());
    Ok(ArtifactDependencyEdge {
        edge_ref: canonical_hash(value)?,
        source_ref: record_ref(&fields[1], "source")?,
        target_ref: record_ref(&fields[2], "target")?,
        target_kind: record_string(&fields[3], "target-kind")?,
        relation: record_string(&fields[4], "relation")?,
        required: is_required,
        scope: record_string(&fields[6], "scope")?,
        evidence_refs: record_ref_sequence(&fields[7], "evidence")?,
        value: value.clone(),
    })
}

pub(in super::super) fn normalize_dependency_edges(
    edges: &[ArtifactDependencyEdge],
) -> Result<NormalizedDependencyEdges> {
    let mut by_ref = std::collections::BTreeMap::new();
    let mut duplicates = Vec::new();
    for edge in edges {
        let parsed = parse_dependency_edge_value(&edge.value)?;
        if by_ref.insert(parsed.edge_ref.clone(), parsed).is_some() {
            push_bounded(
                &mut duplicates,
                edge.edge_ref.clone(),
                MAX_ARTIFACT_DIAGNOSTICS,
                "artifact dependency duplicate refs",
            )?;
        }
    }
    Ok(NormalizedDependencyEdges {
        edges: by_ref.into_values().collect(),
        duplicate_refs: duplicates,
    })
}

pub(in super::super) fn validate_dependency_label(
    value: &str,
    field: molten_preserves_shell::FieldLabel<'_>,
) -> Result<()> {
    validate_non_empty(value, field)?;
    if value.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_') {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "{} {value} must use lowercase ascii, digits, '-' or '_'",
            field.0
        )))
    }
}

pub(in super::super) fn validate_relation_filters(filters: &[String]) -> Result<()> {
    ensure_count_at_most(
        CountLimit {
            count: filters.len(),
            maximum: MAX_ARTIFACT_REF_LIST,
        },
        "artifact impact query relation filters",
    )?;
    for filter in filters {
        validate_dependency_label(filter, molten_preserves_shell::FieldLabel("artifact impact query relation filter"))?;
    }
    Ok(())
}

pub(in super::super) fn relation_allowed(edge: &ArtifactDependencyEdge, filters: &[String]) -> bool {
    filters.is_empty() || filters.iter().any(|filter| filter == &edge.relation)
}

pub(in super::super) fn dependents_from_edges(
    edges: &[ArtifactDependencyEdge],
    subjects: &[String],
    filters: &[String],
) -> Result<Vec<String>> {
    let mut dependents = std::collections::BTreeSet::new();
    for edge in edges {
        if subjects.iter().any(|subject| subject == &edge.target_ref) && relation_allowed(edge, filters) {
            checked_count_sum(
                SumLimit {
                    left: dependents.len(),
                    right: 1,
                    maximum: MAX_ARTIFACT_REF_LIST,
                },
                "artifact impact dependents",
            )?;
            dependents.insert(edge.source_ref.clone());
        }
    }
    Ok(dependents.into_iter().collect())
}

pub(in super::super) fn transitive_dependents_from_edges(
    edges: &[ArtifactDependencyEdge],
    subject_ref: &str,
    filters: &[String],
) -> Result<Vec<String>> {
    let mut visited = std::collections::BTreeSet::new();
    let mut frontier = vec![subject_ref.to_string()];
    while let Some(current) = frontier.pop() {
        let direct = dependents_from_edges(edges, &[current], filters)?;
        for dependent in direct {
            if visited.insert(dependent.clone()) {
                push_bounded(&mut frontier, dependent, MAX_ARTIFACT_REF_LIST, "artifact impact traversal frontier")?;
            }
        }
    }
    Ok(visited.into_iter().collect())
}

pub(in super::super) fn redact_refs(
    refs: &[String],
    hidden: &std::collections::BTreeSet<String>,
) -> Result<Vec<String>> {
    let mut visible = Vec::new();
    for value_ref in refs {
        if !hidden.contains(value_ref) {
            push_bounded(&mut visible, value_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact impact visible refs")?;
        }
    }
    Ok(visible)
}

pub(in super::super) fn redacted_refs(
    refs: &[String],
    hidden: &std::collections::BTreeSet<String>,
) -> Result<Vec<String>> {
    let mut redacted = Vec::new();
    for value_ref in refs {
        if hidden.contains(value_ref) {
            push_bounded(&mut redacted, value_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact impact redacted refs")?;
        }
    }
    Ok(redacted)
}

pub(in super::super) fn impact_query_ref(input: &ArtifactImpactQueryInput, index_ref: &str) -> Result<String> {
    canonical_hash(&record("artifact-impact-query-v1", vec![
        record("subject", vec![string(&input.subject_ref)]),
        record("relations", vec![sequence(input.relation_filters.iter().map(string).collect())]),
        record("transitive", vec![bool_value(input.include_transitive)]),
        record("hidden", vec![refs_sequence(&input.hidden_refs)]),
        record("index", vec![string(index_ref)]),
    ]))
}

pub(in super::super) fn validate_strings(values: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(
        CountLimit {
            count: values.len(),
            maximum: MAX_ARTIFACT_REF_LIST,
        },
        field,
    )?;
    for value in values {
        validate_non_empty(value, lbl(field))?;
    }
    Ok(())
}

pub(in super::super) fn ensure_non_empty(count: usize, label: &str) -> Result<()> {
    if count == 0 {
        Err(Failure::invalid_harness(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

pub(in super::super) fn testable_placeholder_ref(label: &'static str) -> Result<String> {
    canonical_hash(&record("artifact-placeholder-ref", vec![string(label)]))
}

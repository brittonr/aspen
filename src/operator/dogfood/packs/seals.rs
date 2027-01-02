use super::super::*;

pub(in super::super) fn install_job_execute_authority_context(
    registry: &Path,
    job_ref: &str,
    policy_refs: &[String],
    capability_refs: &[String],
) -> Result<String> {
    let subject_ref = dogfood_ref("target-peer-subject")?;
    let context_value = crate::delegation::context_value(crate::delegation::ContextValueInput {
        subject_ref: &subject_ref,
        capabilities: &[crate::delegation::Grant {
            capability: "job:execute".to_string(),
            scope: job_ref.to_string(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before: None,
        expires_at: None,
        revocation_refs: &[],
        key_refs: &[],
        policy_refs,
        evidence_refs: &[dogfood_ref("authority-evidence")?],
    })?;
    let context_ref = crate::codec::canonical_hash(&context_value)?;
    crate::objects::install_artifact(registry, &crate::objects::ArtifactInstallInput {
        kind: "authority-context".to_string(),
        payload: context_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: policy_refs.to_vec(),
        evidence_refs: vec![dogfood_ref("authority-evidence")?],
        installer_ref: dogfood_ref("authority-installer")?,
        capability_refs: capability_refs.to_vec(),
    })?;
    debug_assert!(!context_ref.is_empty());
    debug_assert!(!job_ref.is_empty());
    Ok(context_ref)
}

/// Local dogfood has no authenticated Octet output, so it binds an unqualified fixture gate that no
/// Octet source-gate consumer accepts. Nothing is installed into a registry as an Octet gate
/// receipt.
// r[impl molten.operator_dogfood_node_workflow.spec.unqualified_fixture_gate]
pub(in super::super) fn dogfood_fixture_gate() -> Result<crate::quality::UnqualifiedFixtureGate> {
    crate::quality::UnqualifiedFixtureGate::new(LOCAL_NODE_WORKFLOW_ID)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct DogfoodRepro {
    pub(in super::super) report_ref: String,
    pub(in super::super) gate_ref: String,
    pub(in super::super) bundle_ref: String,
    pub(in super::super) verify_ref: String,
}

pub(in super::super) fn build_dogfood_repro() -> Result<DogfoodRepro> {
    let suite = crate::codec::parse_text(DOGFOOD_HARNESS_SUITE)?;
    let run = crate::testbed::run_suite_value(&suite)?;
    let gate = crate::testbed::receipt_value(&crate::testbed::check_value(&run.report_value)?);
    let gate_ref = crate::codec::canonical_hash(&gate)?;
    let bundle = crate::testbed::sealed_repro_bundle_value_with_command(&run.report_value, &[
        "molten".to_string(),
        "dogfood".to_string(),
        "local-node".to_string(),
    ])?;
    let bundle_ref = crate::codec::canonical_hash(&bundle)?;
    let verify = crate::testbed::repro_verify_receipt_value(&bundle)?;
    let verify_ref = crate::codec::canonical_hash(&verify)?;
    debug_assert!(!gate_ref.is_empty());
    debug_assert!(!verify_ref.is_empty());
    Ok(DogfoodRepro {
        report_ref: run.report_ref,
        gate_ref,
        bundle_ref,
        verify_ref,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct DogfoodEvidenceImportInput<'a> {
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) workflow_value: &'a IoValue,
    pub(in super::super) step_values: &'a [IoValue],
    pub(in super::super) checkpoint_values: &'a [IoValue],
    pub(in super::super) report_value: &'a IoValue,
    pub(in super::super) release_gate_value: Option<&'a IoValue>,
    pub(in super::super) replay_verify_value: &'a IoValue,
    pub(in super::super) replay_index_value: &'a IoValue,
}

pub(in super::super) fn import_dogfood_evidence(input: DogfoodEvidenceImportInput<'_>) -> Result<Vec<String>> {
    let DogfoodEvidenceImportInput {
        ledger_root,
        workflow_value,
        step_values,
        checkpoint_values,
        report_value,
        release_gate_value,
        replay_verify_value,
        replay_index_value,
    } = input;
    let mut imports = Vec::new();
    for value in step_values
        .iter()
        .chain(checkpoint_values.iter())
        .chain(std::iter::once(workflow_value))
        .chain(std::iter::once(report_value))
        .chain(std::iter::once(replay_verify_value))
        .chain(std::iter::once(replay_index_value))
        .chain(release_gate_value)
    {
        let import = crate::journal::import_artifact(ledger_root, value)?;
        imports.push_limited_value(
            crate::codec::canonical_hash(&import.receipt_value)?,
            MAX_OPERATOR_REFS,
            "dogfood ledger import refs",
        )?;
    }
    debug_assert!(imports.len() >= 4);
    debug_assert!(imports.len() <= MAX_OPERATOR_REFS);
    Ok(imports)
}

pub(in super::super) fn service_lifecycle_pass(value: &IoValue) -> bool {
    crate::registry::parse_unit_lifecycle_receipt(value).is_ok_and(|receipt| receipt.decision == "pass")
}

pub(in super::super) fn dirty_state_reason(path: &Path) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    if !path.is_dir() {
        return Ok(Some("dogfood state root exists but is not a directory".to_string()));
    }
    let mut entries = std::fs::read_dir(path).map_err(Failure::from)?;
    if entries.next().transpose().map_err(Failure::from)?.is_some() {
        Ok(Some("dogfood local-node requires a clean empty state root".to_string()))
    } else {
        Ok(None)
    }
}

pub(in super::super) fn dogfood_ref(label: &str) -> Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("operator-dogfood-ref", vec![crate::codec::string(label)]))
}

pub(in super::super) fn validate_workflow_id(value: &str) -> Result<()> {
    validate_non_empty(value, Context("operator workflow id"))?;
    if !value.starts_with("dogfood:") {
        return Err(Failure::invalid_harness(format!("operator workflow id {value} must start with dogfood:")));
    }
    Ok(())
}

pub(in super::super) fn validate_step_name(value: &str) -> Result<()> {
    validate_non_empty(value, Context("operator step name"))?;
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return Err(Failure::invalid_harness(format!("unsupported operator step name {value}")));
    }
    Ok(())
}

pub(in super::super) fn validate_decision(value: &str) -> Result<()> {
    match value {
        "pass" | "deny" | "diagnostic" => Ok(()),
        _ => Err(Failure::invalid_harness(format!("unsupported operator decision {value}"))),
    }
}

pub(in super::super) fn validate_replay_status(value: &str) -> Result<()> {
    match value {
        "deterministic" | "recorded" | "diagnostic" | "non-replayable" => Ok(()),
        _ => Err(Failure::invalid_harness(format!("unsupported operator replay status {value}"))),
    }
}

#[derive(Clone, Copy)]
pub(in super::super) struct CountCap(pub(in super::super) usize);

pub(in super::super) fn validate_non_empty(value: &str, field: Context<'_>) -> Result<()> {
    crate::codec::validate_non_blank(value, crate::codec::FieldLabel(field.0))
}

pub(in super::super) fn validate_ref(value: &str, field: Context<'_>) -> Result<()> {
    crate::codec::validate_content_ref(value)
        .map_err(|error| Failure::invalid_harness(format!("{} must be a canonical content ref: {error}", field.0)))
}

pub(in super::super) fn validate_optional_ref(value: Option<&str>, field: &str) -> Result<()> {
    if let Some(value) = value {
        validate_ref(value, Context(field))
    } else {
        Ok(())
    }
}

pub(in super::super) fn validate_refs(values: &[String], field: &str) -> Result<()> {
    for value in values {
        validate_ref(value, Context(field))?;
    }
    Ok(())
}

pub(in super::super) fn require_non_empty_refs(values: &[String], field: &str) -> Result<()> {
    if values.is_empty() {
        return Err(Failure::invalid_harness(format!("{field} must not be empty")));
    }
    validate_refs(values, field)
}

pub(in super::super) fn ensure_count_at_most(count: usize, maximum: CountCap, label: &str) -> Result<()> {
    if count > maximum.0 {
        Err(Failure::invalid_harness(format!("{label} count {count} exceeds {}", maximum.0)))
    } else {
        Ok(())
    }
}

pub(in super::super) trait PushLimited<T> {
    fn push_limited_value(&mut self, value: T, maximum: usize, label: &str) -> Result<()>;
}

impl<T> PushLimited<T> for Vec<T> {
    fn push_limited_value(&mut self, value: T, maximum: usize, label: &str) -> Result<()> {
        ensure_count_at_most(self.len().saturating_add(1), CountCap(maximum), label)?;
        self.push(value);
        Ok(())
    }
}

pub(in super::super) fn status(value: bool) -> &'static str {
    if value { "pass" } else { "fail" }
}

pub(in super::super) fn refs_sequence(refs: &[String]) -> IoValue {
    crate::codec::sequence(refs.iter().map(crate::codec::string).collect())
}

pub(in super::super) fn strings_sequence(values: &[String]) -> IoValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

pub(in super::super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::string(value)]),
    )
}

pub(in super::super) fn checks_value_from_pairs(checks: &[(&str, &str)]) -> IoValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        checks
            .iter()
            .map(|(name, status)| {
                crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string(status)])
            })
            .collect(),
    )])
}

pub(in super::super) fn step_receipts_sequence(receipts: &[(String, String)]) -> IoValue {
    crate::codec::sequence(
        receipts
            .iter()
            .map(|(name, reference)| {
                crate::codec::record("step", vec![crate::codec::string(name), crate::codec::string(reference)])
            })
            .collect(),
    )
}

pub(in super::super) fn file_refs_sequence(refs: &[(String, String)]) -> IoValue {
    crate::codec::sequence(
        refs.iter()
            .map(|(name, reference)| {
                crate::codec::record("file", vec![crate::codec::string(name), crate::codec::string(reference)])
            })
            .collect(),
    )
}

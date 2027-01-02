pub struct ReportValueInput<'a> {
    pub suite: &'a super::super::model::Suite,
    pub suite_ref: String,
    pub initial_state_hash: String,
    pub final_state_hash: String,
    pub policy_gate: preserves::IOValue,
    pub capability_gate: preserves::IOValue,
    pub budget_gate: preserves::IOValue,
    pub observations: Vec<preserves::IOValue>,
    pub effect_log: Vec<super::super::model::observed::EffectLogEntry>,
    pub budget: &'a super::super::model::Budget,
    pub usage: &'a super::super::model::BudgetUsage,
}

pub fn report_value(input: ReportValueInput<'_>) -> preserves::IOValue {
    let executor_preflights = match super::super::vetting::readiness::executor_preflights_value(input.suite) {
        Ok(value) => value,
        Err(error) => crate::codec::record("executor-preflights-invalid-v1", vec![
            crate::codec::string(crate::codec::HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA),
            crate::codec::record("error", vec![crate::codec::string(error.to_string())]),
        ]),
    };
    debug_assert!(!input.suite_ref.is_empty());
    debug_assert!(!input.final_state_hash.is_empty());
    crate::codec::record("harness-report-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REPORT_SCHEMA),
        crate::codec::string("pass"),
        crate::codec::string("deterministic"),
        crate::codec::string("local-deterministic"),
        crate::codec::string(crate::codec::HASH_ALGORITHM),
        crate::codec::string(input.suite_ref),
        crate::codec::string(input.initial_state_hash),
        crate::codec::string(input.final_state_hash),
        input.suite.source_value.clone(),
        input.policy_gate,
        input.capability_gate,
        input.budget_gate,
        super::super::vetting::roster::actor_registry_value(&input.suite.actors),
        executor_preflights,
        crate::codec::sequence(input.observations),
        super::super::trace::tape::effect_log_value(&input.effect_log),
        super::super::gates::allowance::budget_value(input.budget, input.usage),
    ])
}

pub fn failure_value(
    phase: &str,
    error: &crate::failures::Failure,
    mut diagnostics: Vec<preserves::IOValue>,
) -> preserves::IOValue {
    diagnostics.extend(error_diagnostics(error));
    crate::codec::record("harness-failure-v1", vec![
        crate::codec::string(crate::codec::HARNESS_FAILURE_SCHEMA),
        crate::codec::record("phase", vec![crate::codec::string(phase)]),
        crate::codec::record("kind", vec![crate::codec::string(error_kind(error))]),
        crate::codec::record("message", vec![crate::codec::string(error.to_string())]),
        crate::codec::sequence(diagnostics),
    ])
}

pub fn suite_failure_value(
    phase: &str,
    error: &crate::failures::Failure,
    suite_value: &preserves::IOValue,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(failure_value(phase, error, vec![
        crate::codec::record("suite-ref", vec![crate::codec::string(crate::codec::canonical_hash(suite_value)?)]),
        crate::codec::record("suite", vec![suite_value.clone()]),
    ]))
}

pub fn report_failure_value(
    phase: &str,
    error: &crate::failures::Failure,
    report_value: &preserves::IOValue,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(failure_value(phase, error, vec![
        crate::codec::record("report-ref", vec![crate::codec::string(crate::codec::canonical_hash(report_value)?)]),
        crate::codec::record("report", vec![report_value.clone()]),
    ]))
}

pub fn parse_failure(failure_value: &preserves::IOValue) -> crate::failures::Result<super::super::model::Failure> {
    let failure = super::super::model::fields::simple_record(failure_value, "harness-failure-v1", 5)?;
    let schema = super::super::model::fields::required_string(&failure[0], "failure schema")?;
    if schema != crate::codec::HARNESS_FAILURE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported failure schema {schema}; expected {}",
            crate::codec::HARNESS_FAILURE_SCHEMA
        )));
    }
    let phase_value = crate::codec::value_to_iovalue(&failure[1]);
    let phase_record = super::super::model::fields::simple_record(&phase_value, "phase", 1)?;
    let phase = super::super::model::fields::required_string(&phase_record[0], "failure phase")?;
    if !matches!(phase.as_str(), "preflight" | "execute" | "replay" | "validate" | "export" | "verify" | "unpack") {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported failure phase {phase}")));
    }
    let kind_value = crate::codec::value_to_iovalue(&failure[2]);
    let kind_record = super::super::model::fields::simple_record(&kind_value, "kind", 1)?;
    let kind = super::super::model::fields::required_string(&kind_record[0], "failure kind")?;
    if kind.is_empty() {
        return Err(crate::failures::Failure::invalid_harness("failure kind must not be empty"));
    }
    let message_value = crate::codec::value_to_iovalue(&failure[3]);
    let message_record = super::super::model::fields::simple_record(&message_value, "message", 1)?;
    let message = super::super::model::fields::required_string(&message_record[0], "failure message")?;
    let diagnostic_values = super::super::model::fields::required_sequence(&failure[4], "failure diagnostics")?;
    let mut diagnostics = Vec::with_capacity(diagnostic_values.len());
    for diagnostic in diagnostic_values.iter() {
        diagnostics.push(crate::codec::value_to_iovalue(diagnostic));
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_FAILURE_SCHEMA);
    debug_assert!(!kind.is_empty());
    Ok(super::super::model::Failure {
        failure_ref: crate::codec::canonical_hash(failure_value)?,
        phase,
        kind,
        message,
        diagnostics,
    })
}

pub fn failure_summary(failure_value: &preserves::IOValue) -> crate::failures::Result<String> {
    let failure = parse_failure(failure_value)?;
    Ok(format!(
        "failure {}\nstatus=fail\nphase={}\nkind={}\nmessage={}\ndiagnostics={}",
        failure.failure_ref,
        failure.phase,
        failure.kind,
        failure.message,
        failure.diagnostics.len()
    ))
}

fn error_kind(error: &crate::failures::Failure) -> String {
    match error {
        crate::failures::Failure::Io(_) => "io".to_string(),
        crate::failures::Failure::NodeStateWriteOpenDenied { .. }
        | crate::failures::Failure::NodeStatusHealthOpenDenied { .. } => {
            crate::failures::FailureClass::StorageFailure.code().to_string()
        }
        crate::failures::Failure::Preserves(_) => "preserves".to_string(),
        crate::failures::Failure::InvalidHarness(_) => "invalid-harness".to_string(),
        crate::failures::Failure::Classified { class, .. } => class.code().to_string(),
        crate::failures::Failure::HarnessDivergence(divergence) => divergence.kind.clone(),
    }
}

fn error_diagnostics(error: &crate::failures::Failure) -> Vec<preserves::IOValue> {
    match error {
        crate::failures::Failure::HarnessDivergence(divergence) => {
            let mut diagnostics = Vec::new();
            if let Some(step) = divergence.step {
                diagnostics.push(crate::codec::record("step", vec![crate::codec::u64_value(step)]));
            }
            diagnostics.push(crate::codec::record("expected", vec![crate::codec::string(&divergence.expected)]));
            diagnostics.push(crate::codec::record("actual", vec![crate::codec::string(&divergence.actual)]));
            diagnostics.push(crate::codec::record("detail", vec![crate::codec::string(&divergence.detail)]));
            diagnostics
        }
        crate::failures::Failure::NodeStateWriteOpenDenied { path, errno }
        | crate::failures::Failure::NodeStatusHealthOpenDenied { path, errno, .. } => vec![
            crate::codec::record("path", vec![crate::codec::string(path)]),
            crate::codec::record("errno", vec![crate::codec::string(errno.to_string())]),
            crate::codec::record("phase", vec![crate::codec::string("open-before-write")]),
        ],
        crate::failures::Failure::Io(_)
        | crate::failures::Failure::Preserves(_)
        | crate::failures::Failure::InvalidHarness(_)
        | crate::failures::Failure::Classified { .. } => Vec::new(),
    }
}

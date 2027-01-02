use preserves::ValueImpl;

struct ParsedHeader {
    status: String,
    replay_status: String,
    profile: String,
    hash_algorithm: String,
    suite_ref: String,
    initial_state_hash: String,
    final_state_hash: String,
    suite_value: preserves::IOValue,
    suite: super::super::model::Suite,
}

struct GateSet {
    cursor: usize,
    policy_gate: Option<super::super::model::observed::PolicyGateEvidence>,
    capability_gate: Option<super::super::model::observed::CapabilityGateEvidence>,
    budget_gate: Option<super::super::model::observed::BudgetGateEvidence>,
}

pub fn parse_report(report_value: &preserves::IOValue) -> crate::failures::Result<super::super::model::Report> {
    let report = report_value
        .collect_simple_record("harness-report-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <harness-report-v1 ...>"))?;
    let arity = valid_report_arity(&report)?;
    let header = parsed_header(&report)?;
    let gates = gate_set(&report, arity)?;
    let (cursor, actors) = registry_after_gates(&report, gates.cursor, &header.suite)?;
    let (cursor, executor_preflights) = preflights_after_registry(&report, RecordCursor { index: cursor, arity })?;
    let (cursor, observations) = observations_after(&report, cursor)?;
    let (effect_log, budget) = log_and_budget(&report, cursor, &header.suite)?;
    debug_assert!((13..=17).contains(&arity));
    debug_assert!(cursor < arity);

    Ok(super::super::model::Report {
        report_ref: crate::codec::canonical_hash(report_value)?,
        status: header.status,
        replay_status: header.replay_status,
        profile: header.profile,
        hash_algorithm: header.hash_algorithm,
        suite_ref: header.suite_ref,
        initial_state_hash: header.initial_state_hash,
        final_state_hash: header.final_state_hash,
        suite_value: header.suite_value,
        policy_gate: gates.policy_gate,
        capability_gate: gates.capability_gate,
        budget_gate: gates.budget_gate,
        actors,
        executor_preflights,
        observations,
        effect_log,
        budget,
    })
}

fn valid_report_arity(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<usize> {
    let arity = report.fields_iter().count();
    if !(13..=17).contains(&arity) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected <harness-report-v1 ...> with arity 13, 14, 15, 16, or 17, got {arity}"
        )));
    }
    Ok(arity)
}

fn parsed_header(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<ParsedHeader> {
    let schema = super::super::model::fields::required_string(&report[0], "report schema")?;
    if schema != crate::codec::HARNESS_REPORT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported report schema {schema}; expected {}",
            crate::codec::HARNESS_REPORT_SCHEMA
        )));
    }
    let status = super::super::model::fields::required_string(&report[1], "report status")?;
    if status != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "evidence-bearing report status must be pass, got {status}"
        )));
    }
    let replay_status = super::super::model::fields::required_string(&report[2], "report replay status")?;
    if !matches!(replay_status.as_str(), "deterministic" | "replay" | "record") {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported evidence replay status {replay_status}"
        )));
    }
    let profile = super::super::model::fields::required_string(&report[3], "report profile")?;
    let hash_algorithm = super::super::model::fields::required_string(&report[4], "report hash algorithm")?;
    if hash_algorithm != crate::codec::HASH_ALGORITHM {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported hash algorithm {hash_algorithm}; expected {}",
            crate::codec::HASH_ALGORITHM
        )));
    }
    let suite_ref = super::super::model::fields::required_string(&report[5], "report suite ref")?;
    let suite_value = crate::codec::value_to_iovalue(&report[8]);
    let suite = super::super::model::intake::parse_suite(&suite_value)?;
    let actual_suite_ref = crate::codec::canonical_hash(&suite_value)?;
    if suite_ref != actual_suite_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "suite ref mismatch: report has {suite_ref}, embedded suite hashes to {actual_suite_ref}"
        )));
    }
    debug_assert_eq!(status, "pass");
    debug_assert_eq!(suite_ref, actual_suite_ref);
    Ok(ParsedHeader {
        status,
        replay_status,
        profile,
        hash_algorithm,
        suite_ref,
        initial_state_hash: super::super::model::fields::required_hash(&report[6], "report initial state hash")?,
        final_state_hash: super::super::model::fields::required_hash(&report[7], "report final state hash")?,
        suite_value,
        suite,
    })
}

fn gate_set(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    arity: usize,
) -> crate::failures::Result<GateSet> {
    let mut cursor = 9;
    let policy_gate = optional_policy_gate(report, &mut cursor, arity)?;
    let capability_gate = optional_capability_gate(report, &mut cursor, arity)?;
    let budget_gate = optional_budget_gate(report, &mut cursor, arity)?;
    Ok(GateSet {
        cursor,
        policy_gate,
        capability_gate,
        budget_gate,
    })
}

fn optional_policy_gate(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: &mut usize,
    arity: usize,
) -> crate::failures::Result<Option<super::super::model::observed::PolicyGateEvidence>> {
    if *cursor < arity && super::super::model::fields::value_has_record_label(&report[*cursor], "policy-gate-v1") {
        let parsed = super::super::gates::rules::parse_policy_gate(&crate::codec::value_to_iovalue(&report[*cursor]))?;
        *cursor = (*cursor).saturating_add(1);
        return Ok(Some(parsed));
    }
    Ok(None)
}

fn optional_capability_gate(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: &mut usize,
    arity: usize,
) -> crate::failures::Result<Option<super::super::model::observed::CapabilityGateEvidence>> {
    if *cursor < arity && super::super::model::fields::value_has_record_label(&report[*cursor], "capability-gate-v1") {
        let parsed = super::super::grants::parse_capability_gate(&crate::codec::value_to_iovalue(&report[*cursor]))?;
        *cursor = (*cursor).saturating_add(1);
        return Ok(Some(parsed));
    }
    Ok(None)
}

fn optional_budget_gate(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: &mut usize,
    arity: usize,
) -> crate::failures::Result<Option<super::super::model::observed::BudgetGateEvidence>> {
    if *cursor < arity && super::super::model::fields::value_has_record_label(&report[*cursor], "budget-gate-v1") {
        let parsed = super::super::gates::spend::parse_budget_gate(&crate::codec::value_to_iovalue(&report[*cursor]))?;
        *cursor = (*cursor).saturating_add(1);
        return Ok(Some(parsed));
    }
    Ok(None)
}

fn registry_after_gates(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: usize,
    suite: &super::super::model::Suite,
) -> crate::failures::Result<(usize, Vec<super::super::model::ActorDecl>)> {
    let actors = super::super::vetting::roster::parse_actor_registry(&crate::codec::value_to_iovalue(&report[cursor]))?;
    if actors != suite.actors {
        return Err(crate::failures::Failure::invalid_harness(
            "report actor registry does not match embedded suite actor registry",
        ));
    }
    Ok((cursor.saturating_add(1), actors))
}

#[derive(Clone, Copy)]
struct RecordCursor {
    index: usize,
    arity: usize,
}

fn preflights_after_registry(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: RecordCursor,
) -> crate::failures::Result<(usize, Option<super::super::model::observed::ExecutorPreflightsEvidence>)> {
    if cursor.index < cursor.arity
        && super::super::model::fields::value_has_record_label(&report[cursor.index], "executor-preflights-v1")
    {
        let parsed = super::super::vetting::clearance::parse_executor_preflights(&crate::codec::value_to_iovalue(
            &report[cursor.index],
        ))?;
        return Ok((cursor.index.saturating_add(1), Some(parsed)));
    }
    Ok((cursor.index, None))
}

fn observations_after(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: usize,
) -> crate::failures::Result<(usize, Vec<super::super::model::observed::Observation>)> {
    let observation_values = super::super::model::fields::required_sequence(&report[cursor], "report observations")?;
    let mut observations = Vec::with_capacity(observation_values.len());
    for (position, observation) in observation_values.iter().enumerate() {
        let parsed = super::super::model::decode::parse_observation(observation)?;
        if parsed.index != position as u64 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "observation index mismatch at position {position}: got {}",
                parsed.index
            )));
        }
        observations.push(parsed);
    }
    Ok((cursor.saturating_add(1), observations))
}

fn log_and_budget(
    report: &preserves::Record<preserves::Value<preserves::IOValue>>,
    cursor: usize,
    suite: &super::super::model::Suite,
) -> crate::failures::Result<(Vec<super::super::model::observed::EffectLogEntry>, super::super::model::BudgetEvidence)>
{
    let effect_log_value = crate::codec::value_to_iovalue(&report[cursor]);
    let effect_log = super::super::trace::tape::parse_effect_log(&effect_log_value)?;
    let budget_value = crate::codec::value_to_iovalue(&report[cursor.saturating_add(1)]);
    let budget = super::super::gates::allowance::parse_budget(&budget_value)?;
    if budget.limits != suite.budget {
        return Err(crate::failures::Failure::invalid_harness(
            "report budget limits do not match embedded suite budget",
        ));
    }
    Ok((effect_log, budget))
}

pub fn report_suite_value(report_value: &preserves::IOValue) -> crate::failures::Result<preserves::IOValue> {
    Ok(parse_report(report_value)?.suite_value)
}

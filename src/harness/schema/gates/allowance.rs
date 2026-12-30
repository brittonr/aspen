pub fn budget_limits_value(budget: &super::super::model::Budget) -> preserves::IOValue {
    crate::codec::record("budget-v1", vec![
        crate::codec::string(crate::codec::HARNESS_BUDGET_SCHEMA),
        limits_value(budget),
    ])
}

pub fn budget_value(
    budget: &super::super::model::Budget,
    usage: &super::super::model::BudgetUsage,
) -> preserves::IOValue {
    crate::codec::record("budget-v1", vec![
        crate::codec::string(crate::codec::HARNESS_BUDGET_SCHEMA),
        limits_value(budget),
        crate::codec::record("usage", vec![
            crate::codec::u64_value(usage.steps),
            crate::codec::u64_value(usage.effects),
            crate::codec::u64_value(usage.events),
            crate::codec::u64_value(usage.report_bytes),
        ]),
    ])
}

pub fn parse_budget(value: &preserves::IOValue) -> crate::failures::Result<super::super::model::BudgetEvidence> {
    let budget = super::super::model::fields::simple_record(value, "budget-v1", 3)?;
    let limits = parse_budget_limits_record(&budget)?;
    let usage_value = crate::codec::value_to_iovalue(&budget[2]);
    let usage = super::super::model::fields::simple_record(&usage_value, "usage", 4)?;
    let usage = super::super::model::BudgetUsage {
        steps: super::super::model::fields::required_u64(&usage[0], "budget used steps")?,
        effects: super::super::model::fields::required_u64(&usage[1], "budget used effects")?,
        events: super::super::model::fields::required_u64(&usage[2], "budget used events")?,
        report_bytes: super::super::model::fields::required_u64(&usage[3], "budget used report bytes")?,
    };
    Ok(super::super::model::BudgetEvidence { limits, usage })
}

pub(in super::super) fn parse_budget_limits(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::Budget> {
    let budget = super::super::model::fields::simple_record(value, "budget-v1", 2)?;
    parse_budget_limits_record(&budget)
}

fn limits_value(budget: &super::super::model::Budget) -> preserves::IOValue {
    crate::codec::record("limits", vec![
        crate::codec::u64_value(budget.max_steps),
        crate::codec::u64_value(budget.max_effects),
        crate::codec::u64_value(budget.max_events),
        crate::codec::u64_value(budget.max_report_bytes),
    ])
}

fn parse_budget_limits_record(
    budget: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<super::super::model::Budget> {
    let schema = super::super::model::fields::required_string(&budget[0], "budget schema")?;
    if schema != crate::codec::HARNESS_BUDGET_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported budget schema {schema}; expected {}",
            crate::codec::HARNESS_BUDGET_SCHEMA
        )));
    }
    let limits_value = crate::codec::value_to_iovalue(&budget[1]);
    let limits = super::super::model::fields::simple_record(&limits_value, "limits", 4)?;
    Ok(super::super::model::Budget {
        max_steps: super::super::model::fields::required_u64(&limits[0], "budget max steps")?,
        max_effects: super::super::model::fields::required_u64(&limits[1], "budget max effects")?,
        max_events: super::super::model::fields::required_u64(&limits[2], "budget max events")?,
        max_report_bytes: super::super::model::fields::required_u64(&limits[3], "budget max report bytes")?,
    })
}

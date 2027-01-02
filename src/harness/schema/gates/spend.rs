pub fn validate_budget_fixture_evidence(suite: &super::super::model::Suite) -> crate::failures::Result<()> {
    if suite.budget_explicit {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(
            "missing explicit budget fixture; default resource policy cannot satisfy evidence gates",
        ))
    }
}

pub fn budget_gate_value(budget: &super::super::model::Budget) -> crate::failures::Result<preserves::IOValue> {
    let preflight = super::super::gates::allotment::budget_preflight_material(budget)?;
    Ok(crate::codec::record("budget-gate-v1", vec![
        crate::codec::string(crate::codec::HARNESS_BUDGET_GATE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("budget-ref", vec![crate::codec::string(&preflight.budget_ref)]),
        preflight.nickel_source_value,
        preflight.resource_contract_value,
        preflight.resource_preflight_value,
        budget_gate_checks_value(),
    ]))
}

pub fn parse_budget_gate(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::BudgetGateEvidence> {
    let gate = super::super::model::fields::simple_record(value, "budget-gate-v1", 7)?;
    let schema = super::super::model::fields::required_string(&gate[0], "budget gate schema")?;
    if schema != crate::codec::HARNESS_BUDGET_GATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported budget gate schema {schema}; expected {}",
            crate::codec::HARNESS_BUDGET_GATE_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &gate[1],
        "decision",
        crate::codec::FieldLabel("budget gate decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported budget gate decision {decision}")));
    }
    let budget_ref = super::super::model::fields::required_record_hash(
        &gate[2],
        "budget-ref",
        crate::codec::FieldLabel("budget gate budget ref"),
    )?;
    let nickel_source = super::super::gates::allotment::parse_budget_nickel_source_evidence(&gate[3])?;
    let resource_contract = super::super::gates::allotment::parse_resource_contract_evidence(&gate[4])?;
    let resource_preflight = super::super::gates::allotment::parse_basalt_resource_preflight_evidence(&gate[5])?;
    verify_budget_gate_refs(&budget_ref, &nickel_source, &resource_contract, &resource_preflight)?;
    let ctx = crate::codec::FieldLabel("budget gate");
    let checks = crate::codec::parse_pass_checks(&gate[6], "checks", ctx)?;
    for expected in [
        "budget-schema",
        "canonical-budget-snapshot",
        "explicit-budget-fixture",
        "no-default-resource-policy",
        "resource-policy-preflight",
        "nickel-resource-policy",
        "nickel-resource-export",
        "basalt-resource-receipt",
        "budget-usage-binding",
    ] {
        crate::codec::require_check_name(&checks, expected, ctx)?;
    }
    debug_assert_eq!(decision, "pass");
    debug_assert!(!checks.is_empty());
    Ok(super::super::model::observed::BudgetGateEvidence {
        value: value.clone(),
        budget_ref,
        nickel_source_ref: nickel_source.source_ref,
        nickel_export_ref: nickel_source.export_ref,
        basalt_preflight_ref: resource_preflight.receipt_ref,
        checks,
    })
}

fn verify_budget_gate_refs(
    budget_ref: &str,
    nickel_source: &super::super::gates::allotment::BudgetNickelSourceEvidence,
    resource_contract: &super::super::gates::allotment::ResourceContractEvidence,
    resource_preflight: &super::super::gates::allotment::BasaltResourcePreflightEvidence,
) -> crate::failures::Result<()> {
    if nickel_source.budget_ref != budget_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Nickel resource policy budget ref does not match budget gate ref",
        ));
    }
    if resource_contract.normalized_budget_ref != nickel_source.source_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "resource contract normalized budget source ref does not match Nickel resource policy evidence",
        ));
    }
    if resource_preflight.budget_ref != budget_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt resource preflight budget ref does not match budget gate ref",
        ));
    }
    if resource_preflight.envelope_ref != resource_contract.envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt resource preflight envelope ref does not match resource contract envelope",
        ));
    }
    if resource_preflight.normalized_source_ref != nickel_source.source_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt resource preflight source ref does not match Nickel resource policy evidence",
        ));
    }
    debug_assert_eq!(nickel_source.budget_ref, budget_ref);
    debug_assert_eq!(resource_preflight.envelope_ref, resource_contract.envelope_ref);
    Ok(())
}

pub fn validate_budget_gate_evidence(
    suite: &super::super::model::Suite,
    budget_gate: Option<&super::super::model::observed::BudgetGateEvidence>,
) -> crate::failures::Result<()> {
    if !suite.budget_explicit {
        return Err(crate::failures::Failure::invalid_harness(
            "missing explicit budget fixture; default resource policy cannot satisfy evidence gates",
        ));
    }
    let budget_gate = budget_gate.ok_or_else(|| {
        crate::failures::Failure::invalid_harness(
            "missing budget gate evidence; resource policy must pass preflight before side effects",
        )
    })?;
    let expected_ref =
        crate::codec::canonical_hash(&super::super::gates::allowance::budget_limits_value(&suite.budget))?;
    if budget_gate.budget_ref != expected_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "budget gate ref mismatch: gate has {}, embedded budget hashes to {expected_ref}",
            budget_gate.budget_ref
        )));
    }
    let expected_gate = budget_gate_value(&suite.budget)?;
    let expected_gate_ref = crate::codec::canonical_hash(&expected_gate)?;
    let actual_gate_ref = crate::codec::canonical_hash(&budget_gate.value)?;
    if actual_gate_ref != expected_gate_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "budget gate evidence does not match embedded resource preflight: gate hashes to {actual_gate_ref}, expected {expected_gate_ref}"
        )));
    }
    debug_assert_eq!(budget_gate.budget_ref, expected_ref);
    debug_assert_eq!(actual_gate_ref, expected_gate_ref);
    Ok(())
}

pub(in super::super) fn nickel_budget_source(budget: &super::super::model::Budget, budget_ref: &str) -> String {
    format!(
        "{{\n  schema_version = {},\n  budget_schema = {},\n  budget_ref = {},\n  limits = {{\n    max_steps = {},\n    max_effects = {},\n    max_events = {},\n    max_report_bytes = {},\n  }},\n}}",
        super::super::gates::evaluator::nickel_string(crate::codec::HARNESS_BUDGET_NICKEL_STATIC_SCHEMA),
        super::super::gates::evaluator::nickel_string(crate::codec::HARNESS_BUDGET_SCHEMA),
        super::super::gates::evaluator::nickel_string(budget_ref),
        budget.max_steps,
        budget.max_effects,
        budget.max_events,
        budget.max_report_bytes,
    )
}

fn budget_gate_checks_value() -> preserves::IOValue {
    crate::codec::passing_checks_value(&[
        "budget-schema",
        "canonical-budget-snapshot",
        "explicit-budget-fixture",
        "no-default-resource-policy",
        "resource-policy-preflight",
        "nickel-resource-policy",
        "nickel-resource-export",
        "basalt-resource-preflight",
        "basalt-resource-receipt",
        "budget-usage-binding",
    ])
}
